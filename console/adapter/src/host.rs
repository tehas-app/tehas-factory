//! The host of the adapter's world (10.5, 10.6): the engine and component
//! read once, one instance per caller's pass (`Served` answers each
//! connection on its own thread; here each pass is one connection, and
//! its instance drops when it ends, so nothing is shared between passes
//! or callers), and the accept loop that brings a connection to the
//! served side of `tehas-adapter-api`.
//!
//! Before a frame of a connection is read, its peer passes the one
//! audited check of [`crate::peer`]. Past [`MAX_LIVE`] live instances of
//! the adapter a further connection is closed unread, as #4346 asks of
//! what one caller may hold. With no component the host keeps serving:
//! every call answers as a host that cannot be reached, so no caller
//! reads a value and nothing is ever sent (10.7).
//!
//! The component runs under the store's limits (10.9): [`MEMORY`] of wasm
//! memory for one instance, all its linear memories summed, [`MEMORIES`]
//! memories, [`TABLES`] tables of at most [`TABLE_ELEMENTS`] elements,
//! [`INSTANCES`] core instances, and the answer budgets the shim holds
//! itself. Nothing of its run is unbounded either: the engine has epoch
//! interruption on, one ticker thread advances it by [`shim::TICK`], and
//! the shim arms every entry of the component with the call's bound, the
//! earlier of the caller's deadline, the view's, and the cap of a served
//! call: a component that runs past it is cut there and its call answers
//! the ports' timeout, with nothing sent where the gate made no request
//! in the call and with the request maybe sent where it did. Each entry
//! begins the gate's call with that same bound, so a call begun within
//! its margin sends nothing and every request of it keeps the margin
//! (#4493). The gate's keys are the connection's desk: the token the
//! caller lent with the port call in flight, renewed only inside it over
//! the caller's own socket, and gone when the call ends (10.4, #3338).
//! The `http` import answers from a gate granted the origins of the route
//! table installed beside the component, `dist/routes.json` and
//! `dist/operations.json` as the adapter's release carries them, loaded
//! when the host starts (`Table`, tehas-app/tehas-factory#4569); a table
//! the host refuses holds the adapter with its reason. An entry of a port
//! method begins the gate with that method's call from the table, the
//! instance's repository filling its owner and name and the call's typed
//! arguments the rest:
//! the shim names the port method each call enters and its typed values
//! (`Given::bounded`), and the repository is `TEHAS_REPO`, as the host's
//! config reads it. A table installed where the host is told no
//! repository holds the adapter. An entry of no port method, and one of a
//! method the table routes nothing of, begins the call of no route, so
//! every request of it is refused as off its routes, the answer the gate
//! gives a request past its grant. The wire is the upstream's where the
//! host's settings name one (`egress::config`, 10.4, 10.5): each request
//! leaves through it on a connection of its own, to an address core
//! resolved for its name; with none named, the direct wire of the
//! vetted entry dials the origin's host itself, held to the roots
//! compiled into the binary and never to a refused address
//! (`egress::direct`), and neither path falls back to the other. A remote answers
//! only a URL whose host one of the site's hosts is, judged by the gate's
//! own origin rule (10.7); with no site named yet, no remote crosses. A
//! copy whose type carries the site's naming export promises that
//! confinement, so the host refuses its code host remote with the named
//! reason when the instance's setting names no repository: the
//! confinement cannot rest on a forgotten setting (tehas-app/
//! tehas-factory#5412). A copy built before the naming carries no such
//! promise and answers its remote as it did.

use std::io::ErrorKind;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tehas_adapter_api::bindings::tehas::adapter::outcome as w;
use tehas_adapter_api::bindings::tehas::adapter::{blobs as wb, http as wh, log as wl};
use tehas_adapter_api::blobs::{Files, Given};
use tehas_adapter_api::credential::Minter;
use tehas_adapter_api::credential::{self as cred, CredentialHost, Method};
use tehas_adapter_api::cross::Misnamed;
use tehas_adapter_api::frame::Item;
use tehas_adapter_api::http::grant::{Body, Call, Credential, Grant, Limits, Origin};
use tehas_adapter_api::http::wire::{Cause, Decision, Fault, Incoming, Outgoing, Stamp, Wire};
use tehas_adapter_api::http::{Begin, Gate};
use tehas_adapter_api::lend::Desk;
use tehas_adapter_api::operator::Unreached;
use tehas_adapter_api::stamp::{lent, permissions};
use tehas_adapter_api::words::Keys;
use tehas_adapter_api::{record, serve, shim, sockets, Adapter};
use tehas_ports::reach::edge;
use tehas_ports::{self as p, At, Sent};
use wasmtime::component::{Component, HasSelf, Linker};
use wasmtime::{Engine, ResourceLimiter, Store, StoreLimits, StoreLimitsBuilder};

use crate::config::Config;
use crate::egress::config::app::{self, Reply as AppReply};
use crate::egress::config::mint::DeskAnswer;
use crate::egress::config::signin::{self, Answer as SignInAnswer};
use crate::egress::config::Upstream;
use crate::egress::{direct, Way};
use crate::peer;

include!("host/table.rs");
include!("host/answer.rs");

/// The linear memory of one instance of the adapter, all of its memories
/// together (10.9): a component growing past it is refused the growth,
/// whatever memory it asks it of.
pub const MEMORY: usize = 64 << 20;

/// The linear memories of one instance: the adapter's own and the few the
/// component model builds beside it, no more. The count is a bound of its
/// own; the bytes of all the memories together are held to [`MEMORY`] by
/// the store's limiter, so several memories cannot reach past it between
/// them. The unit's `MemoryMax` is the hard ceiling over all the live
/// instances; a wider count would only let a component make memories to
/// reach that ceiling through several small ones. (Measured on the host's
/// own fixture component; raise it only with the count of memories a real
/// adapter's component shows it needs.)
const MEMORIES: usize = 4;
/// The tables of one instance, function tables of the component model's
/// own and none the ports' answers ride, and the elements of one of them:
/// 65536 at eight bytes is half a MiB, past which a component growing a
/// table to hold an answer is trapped where it should have answered too
/// large (10.9).
const TABLES: usize = 16;
/// The elements of one table (see [`TABLES`]).
const TABLE_ELEMENTS: usize = 1 << 16;
/// The core instances of one pass: the adapter's own and the component
/// model's for its builtins. wasmtime's default of 10000 lets a component
/// make instances to multiply every bound above.
const INSTANCES: usize = 64;

// The host's places, owned by the socket table: the whole, the place
// kept for each of the dispatcher, the console and MCP, the shared
// places, and the bounds of the cycle's socket and the agent's.
pub use tehas_adapter_api::sockets::{
    KEPT, KEPT_EACH, MAX_AGENT, MAX_CYCLE, MAX_GATE, MAX_LIVE, MAX_SHARED,
};

/// What one pass's log may hold before the rest of it is dropped (the
/// caps of part 1.4, kept small until the settings name it).
const LOG_LIMIT: u64 = 1 << 20;

/// The gate's way out, whichever wire it is: one of the host's two
/// wires (`egress::Way`), or a wire of the laws' own in the laws that
/// prove what a request that left the host counts.
struct Egress(Box<dyn Wire + Send>);

impl Wire for Egress {
    fn send(&mut self, out: &Outgoing<'_>) -> Result<Incoming, Fault> {
        self.0.send(out)
    }
    fn send_into(
        &mut self,
        out: &Outgoing<'_>,
        limit: u64,
        into: &mut dyn std::io::Write,
    ) -> Result<Incoming, Fault> {
        self.0.send_into(out, limit, into)
    }
    fn upstream(&self) -> bool {
        self.0.upstream()
    }
}

/// The caps of 10.9, as the gate reads them.
fn limits() -> Limits {
    Limits {
        request: Duration::from_secs(20),
        margin: Duration::from_secs(1),
        answer: 16 << 20,
        body: 8 << 20,
        call: 100,
        pass: 1000,
        redirects: 2,
        unsent: 64,
        // 10.4: a token is renewed while it has fewer than 10 minutes
        // left, so the window is under 600 s, and a renewal is taken only
        // where the new token clears it.
        renew: Duration::from_secs(540),
    }
}

/// The host's answer to the cycle mint port (tehas-factory #4421 G2a):
/// the one request the host makes of its own upstream, made for the two
/// sockets a cycle works on. The bound is never the frame's own
/// entries: the frame carries which of the cycle's two tables to ask
/// for. The host's peer check takes any process of the instance's
/// login user, as on the direct path where that same user reads the
/// App key: the instance group is admitted by the socket directory,
/// not by that check. Any process of that user can choose the
/// writable table through the frame, and nothing wider: the frame's
/// choice is what such a peer controls, and the frame's own
/// scope word binds nothing. The
/// token it hands back is the one the contract's checks kept whole;
/// the host keeps no copy past handing it over the socket, and no
/// token's bytes reach a line: the line names the host's own cause of a
/// refusal, nothing of the answer.
pub struct CycleMint {
    upstream: Option<Upstream>,
    repository: Option<String>,
    log: Arc<dyn Fn(String) + Send + Sync>,
}

impl CycleMint {
    /// A minter for the host's wire: `upstream` is the host's, None on
    /// the direct path, and `repository` the instance's own repository,
    /// the one the answer may name.
    pub fn new(upstream: Option<Upstream>, repository: Option<String>) -> Self {
        CycleMint {
            upstream,
            repository,
            log: Arc::new(|line| eprintln!("adapter: {line}")),
        }
    }

    /// For a law: where the told lines go, instead of the host's log.
    pub fn logged(mut self, log: impl Fn(String) + Send + Sync + 'static) -> Self {
        self.log = Arc::new(log);
        self
    }

    /// The supervisor's lend: a token of the cycle's writes and the
    /// reads of checks, statuses and actions, minted for the host's
    /// supervisor to send its cycle's calls on. It is asked here alone:
    /// no port of any socket answers it, so no container, and no frame
    /// it sends, reaches this table. The token stays with its caller on
    /// the host, as `cycle`'s does until it is handed over a socket.
    pub fn lend(
        &self,
        read_only: bool,
        stamp: &Stamp,
        until: Option<i64>,
    ) -> Result<p::Token, Fault> {
        self.mint_bound(lent(read_only), stamp, until)
    }

    /// One mint of `table` through the upstream, the one way both the
    /// cycle's token and the supervisor's lend are asked.
    fn mint_bound(
        &self,
        table: &[(&str, &str)],
        stamp: &Stamp,
        until: Option<i64>,
    ) -> Result<p::Token, Fault> {
        let Some(upstream) = &self.upstream else {
            // The direct path's named refusal, the answer its own wire
            // gives with no upstream to send through: nothing left the
            // host, and no other frame of the connection changes. The
            // end it makes has one owner, `credential::outcome`, which both
            // this refusal and the served port's map through.
            return Err(Fault::Unavailable(Sent::No));
        };
        let bound: Vec<(String, String)> = table
            .iter()
            .map(|(name, level)| (name.to_string(), level.to_string()))
            .collect();
        let now = SystemTime::now();
        let now_secs = now
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        // The earlier of the frame's deadline and the cap of a served
        // call (10.9), as every other call the host serves: a frame
        // naming no deadline, or one far ahead, holds the host no
        // longer than its own request limit, and a far one cannot
        // overflow the clock.
        let cap = now_secs + limits().request.as_secs() as i64;
        let secs = until.map_or(cap, |u| u.min(cap));
        let left = secs.saturating_sub(now_secs).max(1) as u64;
        let ask = crate::egress::config::mint::Mint {
            request: stamp.request,
            bound: &bound,
            resolved: &stamp.resolved,
            until: UNIX_EPOCH + Duration::from_secs(secs.max(0) as u64),
            deadline: Instant::now() + Duration::from_secs(left),
            answer: limits().answer,
            repository: self.repository.as_deref(),
        };
        let got = upstream.mint(&ask).map(|given| given.token);
        if let Err(Fault::Upstream(_, cause)) = &got {
            // The told line names the cause in the host's own words and
            // nothing of the answer (10.7): no token's bytes are ever
            // in it, as none are in any line of this host.
            (self.log)(format!("mint: {cause}"));
        }
        got
    }
}

impl Minter for CycleMint {
    fn cycle(&self, read_only: bool, stamp: &Stamp, until: Option<i64>) -> Result<p::Token, Fault> {
        // The one source of the bound: the cycle's own pair of tables,
        // the one table beside the stamp. The frame's one bool picks
        // between them, a choice every peer the host's check admits
        // controls: the frame's scope word is read nowhere, so no frame
        // can ask wider than the writable table.
        self.mint_bound(permissions(p::Scope::Cycle, read_only), stamp, until)
    }
}

/// The host's side of the credential port: the desk that answers the
/// five calls of the credential export, entering the component once per
/// call, arming the gate with the call's values, and reading the taken
/// row back into the end's item (tehas-app/tehas-factory#5179). On an
/// upstream row the App, the mint and the sign-in are the host's own
/// questions of the gateway, and the component is entered for none of
/// them. The settings row's host is the only one that takes `for`.
pub struct CredentialDesk {
    rt: Arc<Runtime>,
    way: Option<Way>,
    settings_row: bool,
    /// The evidence of the last call, told in words: every request the
    /// gate recorded with its decision and rule, and the words the rows
    /// took. The laws of the rig end their panics with it, for good: a
    /// rig that says only Refused(Invalid) costs an hour each time, so
    /// the evidence rides the fall (tehas-app/tehas-factory#5533).
    witness: std::sync::Mutex<String>,
    /// The wire a law scripts, made fresh for each pass of the desk:
    /// the credential laws run the desk over a wire that answers as
    /// the code host answers, through the very mount the settings' way
    /// takes (tehas-app/tehas-factory#5533).
    #[cfg(test)]
    test_wire: Option<Box<dyn Fn() -> Box<dyn Wire + Send> + Send + Sync>>,
    /// The lines the desk tells of a failure of the App or mint
    /// question.
    log: Arc<dyn Fn(String) + Send + Sync>,
}

impl CredentialDesk {
    /// The desk of the host's `rt`, going out `way` as its site does,
    /// and taking `for` alone where the settings say this host is the
    /// settings row's (`TEHAS_ADAPTER_FOR`).
    pub fn new(rt: Arc<Runtime>, way: Option<Way>, settings_row: bool) -> Self {
        CredentialDesk {
            rt,
            way,
            settings_row,
            witness: std::sync::Mutex::new(String::new()),
            #[cfg(test)]
            test_wire: None,
            log: Arc::new(|line| eprintln!("adapter: {line}")),
        }
    }

    /// For a law: where the told lines of the App question go.
    #[cfg(test)]
    pub(super) fn logged(mut self, log: impl Fn(String) + Send + Sync + 'static) -> Self {
        self.log = Arc::new(log);
        self
    }

    /// The evidence of the last call, for the panics of the rig laws:
    /// the gate records with their rules and the taken words, as one
    /// line (tehas-app/tehas-factory#5533).
    #[cfg(test)]
    pub(super) fn witness(&self) -> String {
        self.witness.lock().expect("one lock").clone()
    }

    /// The desk of the credential laws: the same desk, the same path,
    /// its pass mounted on the wire the law scripts instead of the
    /// way the settings give. The mount is the production mount, and
    /// no rule of the desk or the gate stands aside for it
    /// (tehas-app/tehas-factory#5533).
    #[cfg(test)]
    pub(super) fn new_with_wire(
        rt: Arc<Runtime>,
        settings_row: bool,
        make: impl Fn() -> Box<dyn Wire + Send> + Send + Sync + 'static,
    ) -> Self {
        CredentialDesk {
            rt,
            way: None,
            settings_row,
            witness: std::sync::Mutex::new(String::new()),
            test_wire: Some(Box::new(make)),
            log: Arc::new(|line| eprintln!("adapter: {line}")),
        }
    }

    /// The refusal of a call the host keeps from its upstream, with its one
    /// line on the log: nobody upstream saw the call, so no other log has it.
    /// The line holds the host's own words, nothing the call said.
    fn kept(&self, what: &str, why: &str) -> p::Outcome {
        (self.log)(format!(
            "{what}: refused here, the upstream was not asked: {why}"
        ));
        p::Outcome::Refused(p::Refusal::Unsupported)
    }

    /// The host's own App answer, asked of its upstream on an upstream
    /// row; None on the direct path, where the component keeps the
    /// answer (tehas-app/tehas-industry#3100). The call's stamp names
    /// the request id and the addresses to dial, as for the mint; with
    /// no stamp the question cannot be formed and ends unreachable
    /// with nothing sent, never in the component.
    fn ask_app(&self, desk: &Desk, end: At) -> Option<AppReply> {
        let Way::Upstream(up) = self.way.as_ref()? else {
            return None;
        };
        let (request, stamp) = match asked_under(desk) {
            Ok(asked) => asked,
            Err(cause) => return Some(AppReply::Unreachable(Sent::No, cause)),
        };
        let (until, deadline) = leaves_by(end);
        let ask = app::App {
            request: Some(request),
            resolved: &stamp.resolved,
            until,
            deadline,
            answer: limits().answer,
            repository: self.rt.repository.as_deref(),
        };
        Some(up.app(&ask))
    }

    /// The host's own mint, asked of its upstream on an upstream row
    /// (tehas-app/tehas-factory#5589), the way the App is asked, under
    /// the call's own id and the addresses its stamp names. The gateway
    /// answers of the host's own repository alone, and the end names
    /// that project with the answer's id and name, and the scope it
    /// minted: the bound comes from the scope that was asked, never a
    /// constant. The desk asks three scopes: the reads its callers prove
    /// with, which is also the cycle's and the session's token of a
    /// read-only instance; the session's, which is the cycle's writable
    /// table, the one [`CycleMint`] gives any caller of these sockets;
    /// and, on the settings row's host alone, the files reads the
    /// settings are pulled with. The factory's cycle and session tokens
    /// are asked here, so the end names their project and its id
    /// (tehas-app/tehas-factory#5638). A call asking any other scope, or
    /// none, is refused before a socket opens, and no token of one scope
    /// goes under the name of another.
    fn ask_mint(
        &self,
        up: &Upstream,
        desk: &Desk,
        scope: Option<p::Scope>,
        end: At,
    ) -> Result<Item, p::Outcome> {
        let Some(scope) = scope.filter(|s| match s {
            p::Scope::Read | p::Scope::Session => true,
            p::Scope::Files => self.settings_row,
            _ => false,
        }) else {
            return Err(self.kept("mint", "this host asks no token of that scope"));
        };
        let (request, stamp) =
            asked_under(desk).map_err(|cause| cred::outcome(Fault::Upstream(Sent::No, cause)))?;
        let (until, deadline) = leaves_by(end);
        let bound: Vec<(String, String)> = permissions(scope, false)
            .iter()
            .map(|(name, level)| (name.to_string(), level.to_string()))
            .collect();
        let ask = crate::egress::config::mint::Mint {
            request: Some(request),
            bound: &bound,
            resolved: &stamp.resolved,
            until,
            deadline,
            answer: limits().answer,
            repository: self.rt.repository.as_deref(),
        };
        match up.mint_credential(&ask) {
            Ok(DeskAnswer::Given(given)) => cred::end_mint(&p::Minted::new(
                given.token,
                scope,
                p::ProjectName::new(given.project_name),
                p::ProjectId::new(given.project_id),
            ))
            .ok_or(p::Outcome::Unread(p::Unread::Inconsistent)),
            Ok(DeskAnswer::SignedOut) => Err(p::Outcome::SignedOut),
            Ok(DeskAnswer::Spent(until)) => Err(p::Outcome::Spent {
                pool: p::Pool::Calls,
                until,
            }),
            Ok(DeskAnswer::NotYet) => {
                // The gateway of the release before this road: the same
                // word the App's road speaks, the industry beside the
                // host to upgrade, and never the word for a down site.
                desk.clone().failed(Cause::NotServed);
                (self.log)("mint: upstream does not serve it".to_string());
                Err(p::Outcome::Refused(p::Refusal::Unsupported))
            }
            Err(why) => {
                if let Fault::Upstream(_, cause) = &why {
                    // The failure is kept for the call's end and told
                    // in the host's own words, as the App's are.
                    desk.clone().failed(*cause);
                    (self.log)(format!("mint: {cause}"));
                }
                Err(cred::outcome(why))
            }
        }
    }

    /// The person behind a finished sign-in, asked of the upstream on an
    /// upstream row: the gateway holds the App's client secret, so the
    /// host asks it for the exchange, and neither the component nor the
    /// caller's holder is asked anything. A refused code ends
    /// `Forbidden`, as the direct path ends it. One request and no
    /// second: a code is spent by its first.
    fn ask_sign_in(
        &self,
        up: &Upstream,
        desk: &Desk,
        args: &cred::Args,
        end: At,
    ) -> Result<Item, p::Outcome> {
        let (Some(code), Some(back)) = (&args.code, &args.back) else {
            return Err(p::Outcome::Refused(p::Refusal::Invalid));
        };
        let (until, deadline) = leaves_by(end);
        let answer = asked_under(desk)
            .map_err(|cause| Fault::Upstream(Sent::No, cause))
            .and_then(|(request, stamp)| {
                up.sign_in(&signin::SignIn {
                    request: Some(request),
                    code,
                    back,
                    resolved: &stamp.resolved,
                    until,
                    deadline,
                    answer: limits().answer,
                })
            });
        let (cause, why) = match answer {
            Ok(SignInAnswer::Person(signed)) => return Ok(cred::end_signed_in(&signed)),
            Ok(SignInAnswer::Refused) => return Err(p::Outcome::Forbidden),
            Ok(SignInAnswer::NotYet) => (
                Some(Cause::NotServed),
                p::Outcome::Refused(p::Refusal::Unsupported),
            ),
            Err(Fault::Upstream(sent, cause)) => {
                (Some(cause), cred::outcome(Fault::Upstream(sent, cause)))
            }
            Err(why) => (None, cred::outcome(why)),
        };
        if let Some(cause) = cause {
            // Kept for the call's end and told in the host's own words,
            // as the App's and the mint's are.
            desk.clone().failed(cause);
            (self.log)(format!("sign-in: {cause}"));
        }
        Err(why)
    }
}

/// Why a call for another project stays here: the gateway answers of the
/// host's own alone.
const ANOTHER: &str = "the call names another project";

/// The stamp of the call in flight and its request id: every question
/// the host asks of its upstream goes out under that id, to the stamp's
/// addresses, and with either missing none can, for the named cause.
fn asked_under(desk: &Desk) -> Result<([u8; 16], Stamp), Cause> {
    let stamp = desk.stamp();
    let request = stamp.request.ok_or(Cause::Unformed)?;
    if stamp.resolved.is_empty() {
        return Err(Cause::NoAddress);
    }
    Ok((request, stamp))
}

/// When a question of the host's own leaves by and stops waiting: the
/// earlier of the call's `end` and the cap of a served call.
fn leaves_by(end: At) -> (SystemTime, Instant) {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
    let secs = end.secs().min(now + limits().request.as_secs() as i64);
    let left = secs.saturating_sub(now).max(1) as u64;
    (
        UNIX_EPOCH + Duration::from_secs(secs.max(0) as u64),
        Instant::now() + Duration::from_secs(left),
    )
}

/// The end of the host's own App answer, one row per kind, in the ends
/// the credential port already speaks: the not-yet word refuses the
/// industry by name and is never the word for a site that is down
/// (tehas-app/tehas-industry#3100).
///
/// What the industry knows of this release is said to the console alone,
/// whose update asks it: a cycle and what runs in it are told no more.
fn app_end(reply: AppReply, socket: Socket) -> Result<Item, p::Outcome> {
    let end = match reply {
        AppReply::Facts(facts) if socket == Socket::Console => {
            return Ok(cred::end_app_whole(&facts))
        }
        AppReply::Facts(facts) => return Ok(cred::end_app(&facts)),
        AppReply::SignedOut => p::Outcome::SignedOut,
        AppReply::Spent(until) => p::Outcome::Spent {
            pool: p::Pool::Calls,
            until,
        },
        AppReply::NotYet => p::Outcome::Refused(p::Refusal::Unsupported),
        AppReply::Unreachable(sent, cause) => cred::outcome(Fault::Upstream(sent, cause)),
        AppReply::Unread => p::Outcome::Unread(p::Unread::Inconsistent),
    };
    Err(end)
}

impl CredentialHost for CredentialDesk {
    fn credential(
        &self,
        socket: Socket,
        method: Method,
        args: &cred::Args,
        for_project: Option<&str>,
        at: Option<At>,
        desk: &Desk,
    ) -> Result<Item, p::Outcome> {
        // The gate's socket holds the credential port for the person's
        // sign-in alone: the code exchange is the host's own edge flow,
        // already the desk's to run, and the other four calls answer
        // Forbidden there (tehas-app/tehas-factory#5179).
        if socket == Socket::PluginGate && !matches!(method, Method::SignedIn) {
            return Err(p::Outcome::Forbidden);
        }
        // `for`: the settings row's host alone takes it, on `app` and
        // on a `files` mint alone, and it must read as a repository.
        // With none, the call is for this host's own project.
        let project: String = match for_project {
            Some(name) => {
                let ok = self.settings_row
                    && method.takes_for(args.scope)
                    && p::RepoName::new(name).is_ok();
                if !ok {
                    return Err(p::Outcome::Refused(p::Refusal::Invalid));
                }
                name.to_string()
            }
            None => self
                .rt
                .repository
                .clone()
                .ok_or(p::Outcome::Refused(p::Refusal::Invalid))?,
        };
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
        let end = at.unwrap_or_else(|| At::new(secs + limits().request.as_secs() as i64));
        // On an upstream row the App's facts are the host's own to
        // ask, held to the host's own repository; the component is not
        // entered for them, and the direct path keeps the component's
        // answer (tehas-app/tehas-industry#3100).
        if matches!(method, Method::App) {
            let own = self
                .rt
                .repository
                .as_deref()
                .is_some_and(|own| own.eq_ignore_ascii_case(&project));
            if matches!(self.way.as_ref(), Some(Way::Upstream(_))) && !own {
                // A `for` naming another repository is refused before
                // anything is asked, or its answer would read as the
                // gateway's own. The host's own name is compared in any
                // letter case, as the answer's is.
                return Err(self.kept("app", ANOTHER));
            }
            if let Some(reply) = self.ask_app(desk, end) {
                if let Some(cause) = reply.cause() {
                    // The failure is kept for the call's end and told
                    // in the host's own words, as the mint's are.
                    desk.clone().failed(cause);
                    (self.log)(format!("app: {cause}"));
                }
                return app_end(reply, socket);
            }
        }
        // On an upstream row the mint is the host's own to ask too: the
        // gateway names its own repository alone, so a `for` naming
        // another is refused before anything is asked, as the App's is.
        // The component is entered for nothing of it, and the direct path
        // keeps the rows and their laws (tehas-app/tehas-factory#5589).
        if matches!(method, Method::Mint) {
            if let Some(Way::Upstream(up)) = self.way.as_ref() {
                let own = self
                    .rt
                    .repository
                    .as_deref()
                    .is_some_and(|own| own.eq_ignore_ascii_case(&project));
                if !own {
                    return Err(self.kept("mint", ANOTHER));
                }
                return self.ask_mint(up, desk, args.scope, end);
            }
        }
        // And so is the sign-in's exchange there: only the gateway holds
        // the client's secret, so the question below is never asked.
        if let (Method::SignedIn, Some(Way::Upstream(up))) = (method, self.way.as_ref()) {
            return self.ask_sign_in(up, desk, args, end);
        }
        // The exchange row of the sign-in reads the App's client from
        // the caller's holder: the desk asks the desk's own connection
        // for it inside a sign-in alone, once, and the answer fills
        // the row's body (tehas-app/tehas-factory#5533). No other of
        // the five asks a holder question of its own: the App's
        // assertion is asked at the rows that sign, by the gate.
        let client = matches!(method, Method::SignedIn)
            .then(|| desk.clone().client(instant_of(end)))
            .flatten()
            .map(|c| edge::Client {
                id: c.id,
                secret: c.secret,
            });
        let values = edge::Values {
            project: project.clone(),
            scope: args.scope,
            code: args.code.clone(),
            back: args.back.clone(),
            name: args.name.clone(),
            client,
        };
        // The call's one name against the rows: the underscore spelling
        // of the method, as the rows and the design have it. The frame
        // word with its dashes is for the frame alone, and no row and
        // no operation of the table ever reads it.
        let word = format!("credentials.{}", method.row_word());
        // One instance, one call: the port keeps nothing between two.
        // A law's desk may stand the same path on a wire it scripts
        // itself: the mount is the same code, only the wire of the
        // settings is replaced, never bypassed (tehas-app/tehas-factory#5533).
        #[cfg(test)]
        let adapter = match &self.test_wire {
            Some(make) => {
                let data = Data::with_wire(
                    &self.rt.plugin,
                    &self.rt.instance,
                    Vec::new(),
                    self.rt.table.clone(),
                    make(),
                    &self.rt.site_hosts,
                    desk.clone(),
                )
                .map_err(|_| p::Outcome::Unavailable {
                    why: p::Passing::Unreachable,
                    sent: p::Sent::No,
                })?;
                mount(&self.rt, data, desk)
            }
            None => instance(&self.rt, desk, self.way.clone()),
        };
        #[cfg(not(test))]
        let adapter = instance(&self.rt, desk, self.way.clone());
        let adapter = match adapter {
            Ok(a) => a,
            Err(_) => {
                return Err(p::Outcome::Unavailable {
                    why: p::Passing::Unreachable,
                    sent: p::Sent::No,
                });
            }
        };
        // The two instants a falling law asks for: the opening and the
        // answer, so a slow law says where its seconds went.
        let began = Instant::now();
        if !adapter.with_data_mut(|d| d.enter_credential(&word, values, end)) {
            return Err(p::Outcome::Refused(p::Refusal::Unsupported));
        }
        // The component's own answer, payload and all: what the `app`
        // and `is-group` exports answer decides their ends, and the
        // host passes it on (tehas-app/tehas-factory#5533).
        let answer = adapter.credential_call(method.word());
        // The word the export itself gave, if it gave one: a plugin
        // that refused the call says so, and its word ends the call
        // rather than the hosts reading of empty rows (tehas-app/
        // tehas-factory#5533).
        let own = answer.as_ref().and_then(|r| r.as_ref().err()).cloned();
        // The three calls the host reads out of the taken rows: an
        // answer of the export decides nothing of them, a request of
        // the wire decides all.
        let host_read = matches!(method, Method::Mint | Method::SignedIn | Method::AppMade);
        adapter.with_data_mut(|d| {
            let unread = d.gate.credential_unread();
            let refused = d.gate.credential_refused();
            // Every request the call made of the gate, refused and
            // sent alike: with none of them the component asked
            // nothing of the wire.
            let asked = !d.gate.records().is_empty();
            // Whether the gate refused a request of this call: before
            // it left, or on a hop after it, so no row of that
            // request ever answered.
            let gate_refused = d.gate.records().iter().any(|r| {
                matches!(
                    r.decision,
                    Decision::Refused(_) | Decision::RefusedAfterSend(_)
                )
            });
            // The same evidence, told in words for the laws panic, the
            // rule of a refused request and the taken words among them
            // (tehas-app/tehas-factory#5533).
            let lines: Vec<String> = d
                .gate
                .records()
                .iter()
                .map(|r| format!("{} {} {} {:?}", r.origin, r.method, r.path, r.decision))
                .collect();
            let told = match d.gate.credential_taken() {
                Some(t) => format!("{t:?}"),
                None => "nothing".to_string(),
            };
            *self.witness.lock().expect("one lock") = format!(
                "the gate: [{}] | the taken: {} | the answer came {:?} after the opening",
                lines.join(" ; "),
                told,
                began.elapsed(),
            );
            let got = credential_item(
                method,
                answer,
                d.gate.credential_taken(),
                &project,
                args.scope,
            );
            // Whether a request of the call has left the gate for the
            // wire: one definition of it, the same reading the walk of
            // the table gives. Once one left, no end of the call says
            // that nothing was sent (tehas-app/tehas-factory#5533).
            let out = d.gate.records().iter().any(|r| left_host(&r.decision));
            let end = credential_end(
                method,
                got,
                own,
                GateReads {
                    unread,
                    refused,
                    gate_refused,
                    asked,
                    out,
                    limit: d.limit,
                },
            );
            // The gateway refused the call's last request for the App
            // itself: whatever word the component made of the denial, the
            // call ends as the refusal it is, its cause beside it.
            let denied = d.gate.records().last().is_some_and(
                |r| matches!(r.decision, Decision::Failed(Fault::Upstream(_, c)) if c.refuses()),
            );
            let end = match end {
                Err(_) if denied => Err(p::Outcome::Forbidden),
                end => limit_held(end, d.limit, now_secs()),
            };
            if host_read && !asked {
                // The one line tells the cause where the outcome cannot
                // (tehas-app/tehas-factory#5533).
                eprintln!(
                    "adapter[{}]: {}: the plugin asked for nothing",
                    self.rt.instance,
                    method.word()
                );
            }
            end
        })
    }
}

/// What the gate read of one credential call, told in the words the end
/// of the call answers to: the answer a row would not take, the code
/// hosts refusal at its own edge, a request the gate refused before or
/// after it left, whether the call asked the wire at all, whether a
/// request of it left (tehas-app/tehas-factory#5533), and the limit its
/// last answer named.
#[derive(Clone, Copy)]
struct GateReads {
    /// An answer the row would not take: fail closed, unread.
    unread: bool,
    /// The code host refused the call at its own edge.
    refused: bool,
    /// The gate refused a request of this call.
    gate_refused: bool,
    /// Whether the call asked the wire anything at all.
    asked: bool,
    /// Whether a request of the call left the gate.
    out: bool,
    /// When the limit ends that the call's last answer says is used up
    /// ([`limit_end`]).
    limit: Option<At>,
}

/// The end of one credential call, read off the values of the call alone
/// with no component and no wire in the room: what the rows gave (`got`),
/// the word the export itself gave (`own`), and the readings the gate
/// made of the call. The unread of a call that would not take an answer,
/// and the code hosts own refusal, stand where they stood. Each
/// credential call has its own instance and its own gate, so no call
/// here meets a value of another (tehas-app/tehas-factory#5533).
fn credential_end(
    method: Method,
    got: Result<Item, p::Outcome>,
    own: Option<p::Outcome>,
    reads: GateReads,
) -> Result<Item, p::Outcome> {
    let out = reads.out;
    let end = credential_end_of(method, got, own, reads);
    // No end of a credential call says sent no once a request of the
    // call has left the gate, and the turn is the last step over every
    // end alike: the word of the plugin, the export's own answer and
    // the read rows all take it, the App and the group included
    // (tehas-app/tehas-factory#5533).
    match end {
        Err(p::Outcome::Unavailable {
            why,
            sent: p::Sent::No,
        }) if out => Err(p::Outcome::Unavailable {
            why,
            sent: p::Sent::Maybe,
        }),
        other => other,
    }
}

fn credential_end_of(
    method: Method,
    got: Result<Item, p::Outcome>,
    own: Option<p::Outcome>,
    reads: GateReads,
) -> Result<Item, p::Outcome> {
    let GateReads {
        unread,
        refused,
        gate_refused,
        asked,
        out: _,
        limit,
    } = reads;
    let host_read = matches!(method, Method::Mint | Method::SignedIn | Method::AppMade);
    if host_read && !asked {
        // The component entered the call and answered it without asking
        // the wire one thing: no row could have taken a word, and the
        // call ends in the hosts own clear word, never as an unread
        // answer (tehas-app/tehas-factory#5533).
        return Err(own.unwrap_or(p::Outcome::Refused(p::Refusal::ReadOnly)));
    }
    if refused {
        // The code host refused the call at its own edge, a 200 of the
        // exchange with an error word and no token: the sign-in ends
        // forbidden, as the design has a refused code end. The gate
        // keeps the call unread as the fail-closed first; the sites own
        // no stands above it, else this end were unreachable
        // (tehas-app/tehas-factory#5533).
        return Err(p::Outcome::Forbidden);
    }
    if unread {
        // An answer the row would not take stands above every other
        // reading: fail closed, unread.
        return Err(p::Outcome::Unread(p::Unread::Inconsistent));
    }
    if let (true, Err(_), Some(until), Some(p::Outcome::Spent { pool, .. })) =
        (host_read, &got, limit, &own)
    {
        // The plugin says a limit is used up, and the answer it ended on
        // says so to the host too. The time is the answer's own, as the
        // host reads it, never the plugin's.
        return Err(p::Outcome::Spent { pool: *pool, until });
    }
    if host_read && gate_refused && got.is_err() {
        if let Some(word) = own {
            // The gate refused a request of this call and the host made
            // no end of its own out of it: a row never answered and took
            // nothing, and the plugin told its own word at the end of the
            // call. The call ends as the refusal the plugin reports,
            // never as the unread of rows that never answered. Where the
            // rows stand taken whole, `got` is the end whatever the
            // plugin says after them: the word of the plugin counts only
            // where the host has no answer of its own to give, else a
            // proven success is thrown away while the thing it proves
            // stands (tehas-app/tehas-factory#5533).
            return Err(word);
        }
    }
    got
}

/// The end's item of one credential call. The `app` and `is-group`
/// calls are the component's to answer: their ends pass the export's
/// own answer on, and the host proves nothing of its own there — the
/// facts, the installed list, the here, and the group answer all come
/// from the component, and a trapped export is an answer the host
/// cannot read. The other three ends are the host's: read out of the
/// row their hops took, the words the reach row's take names record
/// under the names the credential contract gives
/// (`console/adapter-api/src/credential.rs`). A row with no take, or
/// one missing a word the method's end needs, is an answer the host
/// cannot read (tehas-app/tehas-factory#5533).
fn credential_item(
    method: Method,
    answer: Option<Result<shim::CredentialAnswer, p::Outcome>>,
    taken: Option<&edge::Taken>,
    project: &str,
    scope: Option<p::Scope>,
) -> Result<Item, p::Outcome> {
    let unread = || p::Outcome::Unread(p::Unread::Inconsistent);
    match method {
        Method::App => {
            // The component answers the App's facts; the host's own
            // taken row answers its account alone, as the wit has it.
            let facts = match answer.ok_or_else(unread)? {
                Ok(shim::CredentialAnswer::App { grants, on, here }) => (grants, on, here),
                Ok(_) => return Err(unread()),
                Err(why) => return Err(why),
            };
            let row = taken.ok_or_else(unread)?;
            // The App account is the bot's: `account-login` and the id,
            // both, or the answer is unread. Strict stands for the App
            // call alone and stands always: where the component says
            // the App is installed nowhere no install has answered
            // either, and a plugin that leaves the bot row out must not
            // have the slug of the App taken as the account of the
            // call without an id (tehas-app/tehas-factory#5533).
            let account = account_of(row, p::AccountKind::Bot, true)?;
            let on = facts.1.into_iter().map(p::Login::new).collect();
            let mut made = p::AppFacts::new(account, facts.0, on);
            made.here = facts.2;
            Ok(cred::end_app(&made))
        }
        Method::IsGroup => match answer.ok_or_else(unread)? {
            // The row holds no answer to take: the component reads the
            // shown answer's type and says true for an organisation and
            // false for a person, and the host passes that on.
            Ok(shim::CredentialAnswer::Group(group)) => Ok(Item::Bool(group)),
            Ok(_) => Err(unread()),
            Err(why) => Err(why),
        },
        Method::Mint => {
            let row = taken.ok_or_else(unread)?;
            let scope = scope.ok_or_else(unread)?;
            let name = p::ProjectName::new(project.to_string());
            let id = row
                .number(cred::row::PROJECT_ID)
                .map(|n| p::ProjectId::new(n.to_string()))
                .ok_or_else(unread)?;
            let minted = p::Minted::new(token_of(row).ok_or_else(unread)?, scope, name, id);
            cred::end_mint(&minted).ok_or_else(unread)
        }
        Method::SignedIn => {
            let row = taken.ok_or_else(unread)?;
            let account = account_of(row, p::AccountKind::Person, false)?;
            let signed = p::SignedIn::new(account, token_of(row).ok_or_else(unread)?);
            Ok(cred::end_signed_in(&signed))
        }
        Method::AppMade => {
            // The component itself reads the status of the conversion:
            // its verdict ends the call, so a site that does not know
            // the code ends with the site's word and never with the
            // hosts unread of a row that was left empty. The taken row
            // answers the made App.
            match answer.ok_or_else(unread)? {
                Ok(shim::CredentialAnswer::Unit) => {}
                Ok(_) => return Err(unread()),
                Err(why) => return Err(why),
            }
            let row = taken.ok_or_else(unread)?;
            // The made App's figure stands taken as a number, as the
            // row reads the answer's id: the end carries it as text,
            // the way the account id does (tehas-app/tehas-factory#5533).
            let app = match row.number(cred::row::APP) {
                Some(n) => n.to_string(),
                None => row.text(cred::row::APP).ok_or_else(unread)?.to_string(),
            };
            let login = row
                .text(cred::row::LOGIN)
                .map(p::Login::new)
                .ok_or_else(unread)?;
            let key = row.secret(cred::row::KEY).cloned().ok_or_else(unread)?;
            let mut made = p::AppMade::new(app, login, key);
            made.client = match (
                row.text(cred::row::CLIENT_ID),
                row.secret(cred::row::CLIENT_SECRET),
            ) {
                (Some(id), Some(secret)) if !id.is_empty() => {
                    Some(p::Client::new(id.to_string(), secret.clone()))
                }
                _ => None,
            };
            Ok(cred::end_app_made(&made))
        }
    }
}

/// The token a row took, with its end read from the row's own words:
/// the answer's `until`, or now plus `lasts` where the row bounds the
/// life that way (tehas-app/tehas-factory#5533).
fn token_of(row: &edge::Taken) -> Option<p::Token> {
    Some(p::Token::new(
        row.secret(cred::row::TOKEN)?.clone(),
        cred::row::until(row)?,
    ))
}

/// The account a credential row records. Of an App call alone, `strict`
/// stands: then the row must keep the account under `account-login` and
/// prove its stable id both, else the answer is unread — a plugin that
/// leaves the bot row out must not have the slug of the App taken as the
/// account of the call without an id. Of the other calls the older word
/// `login` stands as the fallback for a row that speaks it alone, and
/// the id is read where the row names it
/// (tehas-app/tehas-factory#5533).
fn account_of(
    row: &edge::Taken,
    kind: p::AccountKind,
    strict: bool,
) -> Result<p::Account, p::Outcome> {
    let unread = || p::Outcome::Unread(p::Unread::Inconsistent);
    // The rows keep the account under `account-login`; the older word
    // `login` stands as the fallback for a row that speaks it alone,
    // outside an App call (tehas-app/tehas-factory#5533).
    let login = row
        .text(cred::row::ACCOUNT_LOGIN)
        .or_else(|| (!strict).then(|| row.text(cred::row::LOGIN)).flatten())
        .map(p::Login::new)
        .ok_or_else(unread)?;
    let kind = match row.text(cred::row::KIND) {
        Some("ours") => p::AccountKind::Ours,
        Some("bot") => p::AccountKind::Bot,
        Some("person") => p::AccountKind::Person,
        Some(_) => p::AccountKind::Unknown,
        None => kind,
    };
    let mut account = p::Account::new(p::Realm::CodeHost, login, kind);
    // The id a row proves is a number; the ports' id is its text. An
    // App call is unread without it (tehas-app/tehas-factory#5533).
    account.id = row
        .number(cred::row::ACCOUNT_ID)
        .map(|n| p::AccountId::new(n.to_string()));
    if strict && account.id.is_none() {
        return Err(unread());
    }
    Ok(account)
}

/// The store's data of one pass: the request gate of the instance in
/// flight, the files of the write call in flight, the limits of the
/// instance's memory, and the count of what its log has taken.
pub struct Data {
    gate: Gate<Egress, Desk>,
    files: Files,
    limits: StoreLimits,
    /// The bytes the instance's linear memories have grown by, all of
    /// them together: what the store's limiter holds to [`MEMORY`]. The
    /// pages a memory is made with are none the less counted in the
    /// growth that asks for them; the count of memories and the unit's
    /// `MemoryMax` hold those.
    mem_bytes: usize,
    /// The bytes of the growth the limiter let through last, while its
    /// outcome is open: taken back once if wasmtime then says the growth
    /// failed, and let go at the next question and at every entry, after
    /// which that growth is known to have happened. wasmtime says a growth
    /// failed with no question before it only for a memory of custom page
    /// sizes, which the engine keeps off (`Runtime::open`), so a failure
    /// always pairs with the question just answered.
    pending: Option<usize>,
    logged: u64,
    instance: String,
    /// The time the call in flight must end by, set as the shim enters
    /// it: the earlier of the caller's deadline, the view's, and the cap
    /// of a served call (10.9).
    until: Option<At>,
    /// Whether the gate has made a request that left the host in the
    /// call in flight, read by the shim when it answers a late call
    /// (10.10). Set as the call enters, and since then by its requests.
    asked: bool,
    /// When the limit ends that the last answer shown to the component
    /// says is used up, by the host's own reading ([`limit_end`]). None
    /// where the last request had another answer or none.
    limit: Option<At>,
    /// The hosts a remote may name: the site's own hosts, and the hosts
    /// of the grant's origins (10.7).
    hosts: Vec<String>,
    /// The port call an entry begins the gate with where the table routes
    /// nothing of its method.
    call: Call,
    /// The port method of the call in flight, as the entry named it: the
    /// table's download rows of it alone wall a sink's stream
    /// (`Table::download`). None where the entry named none.
    entered: Option<String>,
    /// The factory's own account id the entry now entering brought, set
    /// by the shim's `Given::owner` and taken by `enter` for the gate:
    /// the comment-edit rule alone reads it, and no entry but the edit
    /// brings one.
    owner: Option<std::num::NonZeroU64>,
    /// The installed adapter's route table: each port method's call, the
    /// origins of the grant and the instance's repository. None where no
    /// table is installed.
    table: Option<Arc<Table>>,
    /// Whether the call in flight began within its margin: none of its
    /// requests leaves, each answers the timeout, sent no (#4493).
    late: bool,
    /// The upstream path's cause the log told last: a line is written
    /// only when it changes.
    told: Option<Cause>,
    /// The pass answers a stranger's handle: every call of it begins
    /// with no credential and no writes, as the shim says when it arms
    /// the entry (`Given::stranger`).
    stranger: bool,
    /// The named reason every code host remote of this pass is refused:
    /// set where the copy carries the site's naming export and the
    /// instance's setting named no repository, absent, malformed, or one
    /// that splits to nothing (tehas-app/tehas-factory#5412). Where it
    /// is set, `remote_hosts` names no host, so the shim's own remote
    /// rule refuses the remote where it judges the host, and nothing is
    /// asked of the wire.
    remote_refused: Option<&'static str>,
    /// The readings of the call in flight a carried send is held to,
    /// while the installed table holds a carrier and the call is begun:
    /// reset as each entry enters, so the record stands begin to end of
    /// one call and no reading of one call serves a write of another
    /// (`Table::carried_law`, `Table::carried_note`).
    carried: Option<Readings>,
    /// The connection's desk, beside the gate's own copy: the entry reads
    /// from it the person whose credential the call's frame carried.
    desk: Desk,
    /// The person credential the laws hand in where a served frame would
    /// have carried one: the desk's open belongs to the api crate, so a
    /// test of the entry names the token here.
    #[cfg(test)]
    test_person: Option<tehas_ports::Token>,
    /// The token the last entry handed the gate as its person, None where
    /// it handed none: the laws read here what the frame's credential
    /// came to.
    #[cfg(test)]
    lent_person: Option<tehas_ports::Token>,
    /// The call the last entry began the gate with, as the gate got it:
    /// the laws of the stranger's call read it.
    #[cfg(test)]
    last: Option<Call>,
}

/// The call an entry begins the gate with where the route table routes
/// nothing of its method: the factory's credential, and no route.
fn no_routes() -> Call {
    Call {
        method: "adapter".to_string(),
        credential: Credential::Factory,
        routes: Vec::new(),
        writes: 0,
    }
}

/// Whether every route of a person's call is rooted: this instance, and
/// the person whose token rides the call, hold every word of it. No
/// route of a persisted document (no reading of a document with a
/// person's credential), no route that reads the reach's search (no
/// search with one), and every variable that names a repository or an
/// account held to the instance's own word: the person's call reaches
/// their own row and their instance's, never a row named on the wire.
fn rooted_for_person(call: &Call, reach: Option<&p::Reach>) -> bool {
    let fold = |s: &str| -> String {
        s.chars()
            .filter(|c| *c != '_')
            .flat_map(char::to_lowercase)
            .collect()
    };
    let search = reach.and_then(|r| r.search.as_ref());
    call.routes.iter().all(|route| {
        if route.persisted.is_some() {
            return false;
        }
        if let Some(field) = search.and_then(|s| s.field.as_deref()) {
            let field = fold(field);
            if route.path.split('/').any(|segment| {
                let word = fold(segment.split(';').next().unwrap_or(segment));
                !word.is_empty() && !segment.starts_with('{') && word == field
            }) {
                return false;
            }
        }
        if let Some(key) = search.and_then(|s| s.key.as_deref()) {
            let key = fold(key);
            if route.query.iter().any(|(k, _)| fold(k) == key) {
                return false;
            }
        }
        route.vars.iter().all(|(name, var)| {
            let key = fold(name);
            let names_one = matches!(
                key.as_str(),
                "owner" | "name" | "namewithowner" | "login" | "user" | "username"
            ) || key.starts_with("repo")
                || reach.is_some_and(|r| {
                    r.locators.iter().any(|w| {
                        let w = fold(w);
                        !w.is_empty() && (key == w || key.starts_with(&w))
                    })
                });
            !names_one
                || matches!(var, Var::Instance(_))
                || key == "name" && reach.is_some_and(|r| name_is_the_label(&route.path, r))
        })
    })
}

/// Whether a `name` variable of a route stands past a root that names
/// the repository by both its words: there the `name` is the label's.
/// A `name` that stands at a place of the root itself, or before it,
/// names no label: the root's places belong to the instance alone.
fn name_is_the_label(path: &str, reach: &p::Reach) -> bool {
    let given: Vec<&str> = path.split('/').collect();
    let is_name = |g: &&str| {
        g.strip_prefix('{')
            .and_then(|g| g.strip_suffix('}'))
            .is_some_and(|w| w.eq_ignore_ascii_case("name"))
    };
    reach.roots.iter().any(|root| {
        let t: Vec<&str> = root.path.split('/').collect();
        t.iter().filter(|s| s.starts_with('{')).count() == 2
            && t.len() < given.len()
            && t.iter().zip(&given).all(|(x, g)| {
                (x.starts_with('{') && g.starts_with('{')) || (!x.starts_with('{') && x == g)
            })
            && !given[..t.len()].iter().any(is_name)
            && given[t.len()..].iter().any(is_name)
    })
}

/// The allow test of the person rule: a route lies with the instance
/// when its origin and path stand under one of the reach's roots and
/// every variable place of such a root is held by a variable the
/// instance holds, it is no persisted document and no search route and
/// hits no search word, and every variable naming a repository or
/// account holds the instance's word. The rule holds by itself: a root
/// brace matched by no variable of the instance, be it a word of
/// another repository or a name from the wire, opens nothing.
fn lies_within(
    origin: &str,
    path: &str,
    persisted: bool,
    search_row: bool,
    keys: &[String],
    vars: &[(&String, bool)],
    reach: &p::Reach,
) -> bool {
    if persisted || search_row {
        return false;
    }
    let fold = |s: &str| -> String {
        s.chars()
            .filter(|c| *c != '_')
            .flat_map(char::to_lowercase)
            .collect()
    };
    let given: Vec<&str> = path.split('/').collect();
    let opens = reach.roots.iter().any(|root| {
        let t: Vec<&str> = root.path.split('/').collect();
        origin == root.origin
            && given.len() >= t.len()
            && t.iter()
                .zip(&given)
                .all(|(x, g)| x.starts_with('{') || x == g)
            && t.iter().enumerate().all(|(i, x)| {
                !x.starts_with('{')
                    || given[i]
                        .strip_prefix('{')
                        .and_then(|g| g.strip_suffix('}'))
                        .is_some_and(|w| {
                            let w = fold(w);
                            vars.iter().any(|(name, bound)| *bound && fold(name) == w)
                        })
            })
    });
    if !opens {
        return false;
    }
    if let Some(field) = reach.search.as_ref().and_then(|s| s.field.as_deref()) {
        let field = fold(field);
        if given.iter().any(|s| {
            let word = fold(s.split(';').next().unwrap_or(s));
            !word.is_empty() && !s.starts_with('{') && word == field
        }) {
            return false;
        }
    }
    if let Some(key) = reach.search.as_ref().and_then(|s| s.key.as_deref()) {
        let key = fold(key);
        if keys.iter().any(|q| fold(q) == key) {
            return false;
        }
    }
    vars.iter().all(|(name, bound)| {
        let key = fold(name);
        let names_one = matches!(
            key.as_str(),
            "owner" | "name" | "namewithowner" | "login" | "user" | "username"
        ) || key.starts_with("repo")
            || reach.locators.iter().any(|w| {
                let w = fold(w);
                !w.is_empty() && (key == w || key.starts_with(&w))
            });
        !names_one || *bound || key == "name" && name_is_the_label(path, reach)
    })
}

/// Whether a planned route of a served method lies with the instance.
fn route_lies(r: &Route, reach: &p::Reach) -> bool {
    let keys: Vec<String> = r.query.iter().map(|(k, _)| k.clone()).collect();
    let vars: Vec<(&String, bool)> = r
        .vars
        .iter()
        .map(|(n, v)| (n, matches!(v, Var::Instance(_))))
        .collect();
    lies_within(
        &r.origin,
        &r.path,
        r.persisted.is_some(),
        false,
        &keys,
        &vars,
        reach,
    )
}

/// Whether a row of the entry naming a served method lies with the
/// instance: a row like `GET /user/{id}` stands under no root and falls.
fn row_lies(r: &p::Exact, reach: &p::Reach) -> bool {
    let doc = reach.persisted.as_ref();
    let stored =
        doc.is_some_and(|d| d.origin == r.origin && d.path == r.path && r.method == "POST");
    let keys: Vec<String> = r.keys.keys().cloned().collect();
    let vars: Vec<(&String, bool)> = r
        .vars
        .iter()
        .map(|(n, v)| (n, v.source == p::Source::Instance))
        .collect();
    lies_within(
        &r.origin,
        &r.path,
        stored,
        r.search == Some(true),
        &keys,
        &vars,
        reach,
    )
}

/// The gate's route of a person row of the vetted entry: the row's own
/// template and method, its body the writer's cap.
fn person_row(row: &p::Exact) -> Route {
    let write = matches!(row.method.as_str(), "POST" | "PATCH" | "PUT" | "DELETE");
    Route {
        origin: row.origin.clone(),
        method: row.method.clone(),
        path: row.path.clone(),
        vars: Vec::new(),
        query: Vec::new(),
        body: write.then_some(REST_WRITE_BODY),
        write,
        idempotent: !write,
        persisted: None,
    }
}

impl Data {
    /// The data of a pass of `plugin` in the instance `instance`, under
    /// the installed adapter's `table`, with `site_hosts` as the hosts its
    /// site serves: a remote crosses only a URL whose host is one of them,
    /// or of a granted origin. `desk` is the connection's, the gate's keys.
    fn new(
        plugin: &str,
        instance: &str,
        table: Option<Arc<Table>>,
        site_hosts: &[String],
        desk: Desk,
        way: Way,
    ) -> Result<Data, String> {
        // The table's origins are granted. The way out is the one the
        // settings gave: the upstream's client where they name an
        // upstream, the direct wire where they name none. No fallback
        // in either direction.
        let wire: Box<dyn Wire + Send> = match way {
            Way::Upstream(up) => Box::new(up),
            Way::Direct(direct) => Box::new(direct),
        };
        Data::with_wire(plugin, instance, Vec::new(), table, wire, site_hosts, desk)
    }

    /// As [`Data::new`], with the gate granted `origins` beside the
    /// table's and sending through `wire`.
    fn with_wire(
        plugin: &str,
        instance: &str,
        mut origins: Vec<Origin>,
        table: Option<Arc<Table>>,
        wire: Box<dyn Wire + Send>,
        site_hosts: &[String],
        desk: Desk,
    ) -> Result<Data, String> {
        origins.extend(table.iter().flat_map(|t| t.origins.iter().cloned()));
        let repository = table.as_ref().and_then(|t| t.repository.clone());
        // The gate judges every call against the reach the vetted entry
        // holds, beside the granted origins: a table of no entry keeps
        // the reach's rules inert, as it did before the entry held one.
        let grant = match table.as_ref().and_then(|t| t.reach.clone()) {
            Some(reach) => granted(origins.clone(), &reach)?,
            None => Grant::new(origins.clone(), &[], &[])?,
        };
        let mut hosts: Vec<String> = site_hosts.to_vec();
        hosts.extend(
            origins
                .iter()
                .filter_map(|o| o.url().host_str().map(str::to_string)),
        );
        // The desk the gate holds is also the entry's: it reads there the
        // person credential the call's frame carried.
        let held = desk.clone();
        Ok(Data {
            gate: Gate::new(
                plugin,
                instance,
                repository.as_deref(),
                grant,
                limits(),
                Egress(wire),
                desk,
            ),
            files: Files::default(),
            limits: StoreLimitsBuilder::new()
                .memories(MEMORIES)
                .tables(TABLES)
                .table_elements(TABLE_ELEMENTS)
                .instances(INSTANCES)
                .build(),
            mem_bytes: 0,
            pending: None,
            logged: 0,
            instance: instance.to_string(),
            until: None,
            asked: false,
            limit: None,
            hosts,
            call: no_routes(),
            entered: None,
            owner: None,
            table,
            late: false,
            told: None,
            stranger: false,
            remote_refused: None,
            carried: None,
            desk: held,
            #[cfg(test)]
            test_person: None,
            #[cfg(test)]
            lent_person: None,
            #[cfg(test)]
            last: None,
        })
    }

    /// The person's plan of a served method, its routes read by the allow
    /// test: without person rows the call goes whole only while every
    /// planned route and every entry row of another class naming it lies,
    /// the call standing rooted; with them, on the rows and the allowed
    /// planned routes alone. A person row with vars or keys refuses whole.
    fn person_call(&self, name: &str, args: Values<'_>) -> Option<Call> {
        let table = self.table.as_ref()?;
        let reach = table.reach.as_ref()?;
        let fits = |w: &str| w == name || w.replace('_', "-") == name.replace('_', "-");
        let names = |ms: &[String]| ms.iter().any(|m| fits(m));
        let person = |r: &&p::Exact| r.credential == p::Class::Person;
        let rows: Vec<Route> = reach
            .exact
            .iter()
            .filter(|r| names(&r.methods) && person(r))
            .map(person_row)
            .collect();
        let carries = reach
            .exact
            .iter()
            .any(|r| names(&r.methods) && person(&r) && !(r.vars.is_empty() && r.keys.is_empty()));
        let exact_bad = reach
            .exact
            .iter()
            .any(|r| names(&r.methods) && !person(&r) && !row_lies(r, reach));
        let mut call = table.call(name, args)?;
        call.credential = Credential::Person;
        let refuse = if rows.is_empty() {
            !(call.routes.iter().all(|r| route_lies(r, reach))
                && rooted_for_person(&call, Some(reach))
                && !exact_bad)
        } else if exact_bad || carries {
            true
        } else {
            call.routes.retain(|r| route_lies(r, reach));
            call.routes.extend(rows);
            call.writes = call
                .routes
                .iter()
                .filter(|r| r.write)
                .count()
                .try_into()
                .ok()?;
            false
        };
        if refuse {
            call.routes.clear();
            call.writes = 0;
        }
        Some(call)
    }

    /// The entry of a port call, bound to end by `end`: the gate's call of
    /// the last entry ends, and this one begins with the call of the port
    /// method `method` names from the table, its variables filled from
    /// the call's typed values (`Table::call`), as the shim names them.
    /// With no method named, or one the table routes nothing of, it begins
    /// with no route, so every request of it is refused.
    fn enter(&mut self, method: Option<(&str, Values<'_>)>, end: At) {
        self.until = Some(end);
        self.entered = method.map(|(m, _)| m.to_string());
        // What the last entry held, its token among it, goes.
        self.gate.end();
        // The comment-edit rule rides the entry alone: the bot it brought
        // and its named comment, taken here so no later call keeps them.
        let owner = self.owner.take();
        let named = method
            .and_then(|(_, args)| args("id"))
            .filter(|v| v.len() == 1)
            .map(|mut v| v.remove(0));
        // The person rule, its own step above the standing arm: where the
        // desk lends a person and the method is one a person is served,
        // the call takes the plan of `Data::person_call`.
        let mut planned = None;
        let handed = self.desk.person();
        #[cfg(test)]
        let handed = handed.or_else(|| self.test_person.clone());
        if !self.stranger && handed.is_some() {
            planned = method.and_then(|(m, args)| {
                let (port, method) = m.split_once('.')?;
                tehas_adapter_api::lend::serves_person(port, method)
                    .then(|| self.person_call(m, args))
                    .flatten()
            });
        }
        // The five credential calls are the host's credential port's
        // alone: whatever a component, a caller on the socket or a
        // plugin asks by a credentials word, no route of it begins, for
        // the methods of the component's table stay closed over the
        // five and the entry's rows answer the host's desk alone
        // (tehas-app/tehas-factory#5533).
        // The standing port method is the host's own read: the pair of
        // rows of the standing read of the vetted entry, planned beside
        // the table's credential plan, held by the gate by the rows
        // themselves and armed by the host alone. With no such pair the
        // call begins with no route, and nothing of it leaves
        // (tehas-app/tehas-factory#5243).
        // The stranger's handle plans nothing of the pair: a handle of
        // nobody that asks a standing begins with no route, so nothing
        // of it is ever sent (tehas-app/tehas-factory#5243).
        let standing = !self.stranger && method.is_some_and(|(m, _)| m == shim::STANDING_PORT);
        let mut call = if standing {
            self.table
                .as_ref()
                .and_then(|t| t.reach.as_ref())
                .and_then(shim::standing_plan)
                .unwrap_or_else(|| self.call.clone())
        } else {
            method
                .filter(|(m, _)| !m.starts_with("credentials."))
                .and_then(|(m, args)| self.table.as_ref()?.call(m, args))
                .unwrap_or_else(|| self.call.clone())
        };
        if self.stranger {
            // A stranger reads public pages with no credential and
            // writes nothing, whatever call the table named: the gate
            // sends a hop of no credential bare, and a call of no
            // writes holds every write.
            call.credential = Credential::None;
            call.writes = 0;
        }
        // A call whose frame carried a person's credential runs under
        // theirs alone. Only a table call that asks the person's own
        // credential may go, and only with routes rooted in this
        // instance: no persisted document, no search, and no variable
        // naming a repository or an account but the instance's own word.
        // A call that breaks the law is sent nothing; one that asks a
        // person with no credential carried begins nothing at all, the
        // gate holding the pairing to be its own.
        let lent = self.desk.person();
        #[cfg(test)]
        let lent = lent.or_else(|| self.test_person.clone());
        let rooted = call.credential == Credential::Person
            && rooted_for_person(&call, self.table.as_ref().and_then(|t| t.reach.as_ref()));
        if lent.is_some() && !rooted {
            call.routes.clear();
            call.writes = 0;
        }
        // The person's plan stands over the call the table named.
        let carried = planned.is_some();
        if planned.as_ref().is_some_and(|plan| plan.routes.is_empty()) {
            // Refused whole: the desk keeps it, so the end can say that a
            // person is not served this.
            self.desk.refused_person();
        }
        call = planned.unwrap_or(call);
        #[cfg(test)]
        {
            self.last = Some(call.clone());
        }
        let person = (carried || rooted).then_some(lent).flatten();
        #[cfg(test)]
        {
            self.lent_person = person.clone();
        }
        // The standing pair goes under the gate's entry opening, held
        // by the rows themselves, and the host arms it alone: the id
        // the caller carried fills the account row's place, and the
        // instance's own project the permission row's. Where the entry
        // carries no such pair, or the opening refuses it, the call
        // begins with no route and no standing is ever read
        // (tehas-app/tehas-factory#5243).
        let begun = if standing {
            let values = edge::Values {
                project: self
                    .table
                    .as_ref()
                    .and_then(|t| t.repository.clone())
                    .unwrap_or_default(),
                name: method
                    .and_then(|(_, args)| args("who"))
                    .filter(|v| v.len() == 1)
                    .map(|mut v| v.remove(0)),
                scope: None,
                code: None,
                back: None,
                client: None,
            };
            match self.gate.begin_entry(call, instant_of(end)) {
                Ok(()) => {
                    self.gate.arm_credential(values);
                    Ok(())
                }
                Err(Begin::Late) => Err(Begin::Late),
                Err(_) => self.gate.begin(no_routes(), instant_of(end), None),
            }
        } else {
            self.gate.begin(call, instant_of(end), person)
        };
        self.late = matches!(begun, Err(Begin::Late));
        if method.is_some() {
            self.gate.edits(named.as_deref(), owner);
        }
        // The call entering now has made no request yet.
        self.asked = false;
        // What the last call read for its carried send goes with it: a
        // carried write is held to the readings of this call alone, from
        // here to the next entry.
        self.carried = self
            .table
            .as_ref()
            .and_then(|t| t.carrier.as_ref())
            .map(|_| Vec::new());
        // A growth of an earlier call has happened by now.
        self.pending = None;
    }

    /// What `enter` sets beside the gate: the bound of the call, the
    /// mark an entry takes with it, and the readings that begin anew
    /// with it. The call the gate holds stands as it is, so an armed
    /// credential call of the ports lives from its arming to its
    /// answer and never stands for the next caller
    /// (`Given::bounded_export`, tehas-app/tehas-factory#5533).
    fn enter_export_bound(&mut self, end: At) {
        self.until = Some(end);
        self.owner.take();
        self.asked = false;
        self.carried = self
            .table
            .as_ref()
            .and_then(|t| t.carrier.as_ref())
            .map(|_| Vec::new());
        self.pending = None;
    }

    /// The entry of one credential call: the gate's call of the last
    /// entry ends, and this one begins with the table's call of the
    /// method `name` names, the gate armed with `values` so its hops
    /// render and take the credential row (#5179). Whether the table
    /// routed it: with no route, nothing of it begins.
    fn enter_credential(&mut self, name: &str, values: edge::Values, end: At) -> bool {
        self.until = Some(end);
        self.entered = None;
        self.gate.end();
        // The plan is the vetted entry's, never the component's file:
        // the exact rows of the reach whose methods name the call, held
        // to the credential ports alone (tehas-app/tehas-factory#5533).
        let Some(call) = self.table.as_ref().and_then(|t| t.credential_call(name)) else {
            return false;
        };
        // The gate holds the plan by the rows themselves: the entry's
        // grammar read once at its acceptance, never as a template the
        // adapter speaks (tehas-app/tehas-factory#5533).
        let begun = self.gate.begin_entry(call, instant_of(end));
        self.late = matches!(begun, Err(Begin::Late));
        if begun.is_err() {
            return false;
        }
        self.gate.arm_credential(values);
        self.asked = false;
        self.limit = None;
        self.carried = None;
        self.pending = None;
        true
    }
}

/// Whether this decision of the gate is a request that left the host: an
/// answer came, or the bytes were out before the refusal or the failure
/// (10.10). A request the gate refused, held or cut asked nothing of the
/// wire, and keeps a late call's answer at `sent no`.
fn left_host(decision: &Decision) -> bool {
    match decision {
        Decision::Answered | Decision::RefusedAfterSend(_) => true,
        Decision::Failed(fault) => match fault {
            Fault::Timeout(s) | Fault::Unavailable(s) | Fault::Upstream(s, _) => *s == Sent::Maybe,
            Fault::TooLarge => true,
        },
        Decision::Refused(_) | Decision::Held => false,
    }
}

/// The longest a limit is told to last, whatever time its answer named: an
/// hour, as `host/docs/contract.md` has it. The floor of a minute is
/// [`tehas_core::retry::spent`]'s.
const LIMIT_CAP: i64 = 3_600;

/// `end` with the time of a used-up limit as the host has it: the time it
/// read itself (`limit`), and the minute of a limit that named none where it
/// read no limit. A time the plugin names is told to no one.
fn limit_held(
    end: Result<Item, p::Outcome>,
    limit: Option<At>,
    now: i64,
) -> Result<Item, p::Outcome> {
    match end {
        Err(p::Outcome::Spent { pool, .. }) => {
            let until = limit.map(|at| at.secs().min(now.saturating_add(LIMIT_CAP)));
            Err(tehas_core::retry::spent(pool, now, until))
        }
        end => end,
    }
}

/// When the limit ends that `answer` says is used up: a 403 or a 429 whose
/// headers say a limit and name its time. None for every other answer, a
/// 403 that only denies and a limit with no time among them.
fn limit_end(answer: &wh::Answer, now: i64) -> Option<At> {
    if !matches!(answer.status, 403 | 429) {
        return None;
    }
    let header = |name: &str| {
        let named = |(k, _): &&(String, String)| k.eq_ignore_ascii_case(name);
        answer.headers.iter().find(named).map(|(_, v)| v.trim())
    };
    tehas_core::retry::header_limit(
        header("x-ratelimit-remaining"),
        header("x-ratelimit-reset"),
        header("retry-after"),
        now,
    )?
    .map(At::new)
}

/// The second name documents give the closing position, the one the
/// reach names as its cut.
const CLOSERS: &str = "closers";

/// The one key of a count: the field of a word of the reach's `linked`
/// that holds how many there are and none of them.
const COUNTED: &str = "blockedBy";

/// The answer-check words the host hands the walk of a persisted answer,
/// the interim set of this line: the entry's reach carries the words of
/// a provider, and this set stands where the answers pass left it until
/// the later pass reads them from the reach. The field names the walk
/// reads are held here and nowhere else, so the walk itself names none.
/// A persisted answer the host cannot give words for is held whole: the
/// walk reads no word the host does not hand it.
///
/// [`CLOSERS`] stands beside it: the reach names one closing position, and
/// documents ask for that position under a second name too. So does
/// [`COUNTED`]: `linked` names the one field that may hold a count, and the
/// reach has no list for the key of the count itself. The entry's `linked`
/// names other fields besides, and none of those may hold one.
fn shipped_answers() -> tehas_ports::Answers {
    use std::collections::BTreeMap;
    use tehas_ports::{AnswerIdentity, AnswerRoot};
    let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<Vec<String>>();
    let mut roots: BTreeMap<String, AnswerRoot> = BTreeMap::new();
    roots.insert("repository".to_string(), AnswerRoot::Own);
    roots.insert("search".to_string(), AnswerRoot::Found);
    roots.insert("viewer".to_string(), AnswerRoot::This);
    roots.insert("nodes".to_string(), AnswerRoot::Ids);
    tehas_ports::Answers {
        data: "data".to_string(),
        roots,
        identity: AnswerIdentity {
            at: words(&["repository", "baseRepository"]),
            number: "databaseId".to_string(),
            name: "nameWithOwner".to_string(),
        },
        references: words(&[
            "closingIssuesReferences",
            "closers",
            "closedByPullRequestsReferences",
            "blockedBy",
            "subIssues",
            "parent",
            "source",
            "closer",
            "blockingIssue",
        ]),
        accounts: words(&[
            "author",
            "editor",
            "actor",
            "assignee",
            "assignees",
            "mergedBy",
            "tagger",
        ]),
        account_keys: words(&["__typename", "login", "databaseId", "date"]),
        self_keys: words(&["login", "databaseId", "__typename"]),
        stub_keys: words(&[
            "__typename",
            "number",
            "state",
            "merged",
            "url",
            "repository",
            "baseRepository",
        ]),
        bare_keys: words(&["__typename", "oid"]),
        connection: words(&["totalCount", "pageInfo", "nodes"]),
        items: "nodes".to_string(),
        linked: words(&["issueDependenciesSummary"]),
        cut: Some("closedByPullRequestsReferences".to_string()),
    }
}

impl wh::Host for Data {
    fn request(&mut self, req: wh::Outbound) -> Result<wh::Answer, wh::Error> {
        self.limit = None;
        // A call begun within its margin has no call in the gate: its
        // requests answer the ports' timeout with nothing sent. One begun
        // in time is held by the gate to the deadline it began with, the
        // margin kept at each request (10.9, the paging case of 10.3).
        if self.late {
            return Err(wh::Error::Timeout(w::Sent::No));
        }
        // A download row is never a parsed answer: the row the table
        // plans as bytes goes out on the streaming path alone, and a
        // parsed request that fits one is refused here, before its first
        // byte and before anything is asked of the wire or the keys.
        if self.download(&req).is_some() {
            return Err(wh::Error::Refused(wh::Rule::Route));
        }
        let before = self.gate.records().len();
        // The carried send's law comes before the gate: a write that
        // carries a figure the call's own readings do not hold is
        // refused here, before its first byte, with nothing asked of the
        // wire. A lawful send keeps no mark of the carrier on its
        // answer: it inherits the funnel's standing transport laws.
        if let Some(rule) = self.carried_law(&req) {
            return Err(wh::Error::Refused(rule));
        }
        // The row-named reading is noted from the relayed answer, so the
        // request is kept while the gate has it.
        let keeping = self.carried.as_ref().map(|_| req.clone());
        // A persisted read is known by the word the entry's reach gives
        // its document: the request's last segment names the persisted
        // path's last word, in any case or escape (`Table::persists`,
        // read the whole way the fit read the table at load).
        let persisted = self
            .table
            .as_ref()
            .is_some_and(|t| t.persists(&req.origin, &req.method, &req.path));
        let mut out = wh::Host::request(&mut self.gate, req);
        self.limit = out.as_ref().ok().and_then(|a| limit_end(a, now_secs()));
        if let Some(req) = keeping {
            self.carried_note(&req, &out);
        }
        // The call in flight has sent something when the gate let a
        // request out: a late answer of the call says `sent maybe` then.
        if self.gate.records()[before..]
            .iter()
            .any(|r| left_host(&r.decision))
        {
            self.asked = true;
        }
        for line in self.told(before) {
            eprintln!("adapter[{}]: {line}", self.instance);
        }
        if let Some(words) = self.gate.page_refused() {
            eprintln!("adapter[{}]: {words}", self.instance);
        }
        if persisted {
            if let Ok(answer) = &mut out {
                let repository = self.table.as_ref().and_then(|t| t.repository.clone());
                match checked_persisted_answer(
                    &answer.body,
                    repository.as_deref(),
                    Some(&shipped_answers()),
                ) {
                    Checked::Pass => {}
                    Checked::Cut { body, cut, moved } => {
                        // The cut body is the answer's own bytes with
                        // the refused references and the moved tickets
                        // spliced down to their coordinates: a line names
                        // the count of each and nothing else of the
                        // answer.
                        if cut > 0 {
                            eprintln!("adapter[{}]: {}", self.instance, cut_line(cut));
                        }
                        if moved > 0 {
                            eprintln!("adapter[{}]: {}", self.instance, moved_line(moved));
                        }
                        // A `content-length` on the answer names the
                        // body the cut just replaced, and would tell
                        // the size of the dropped content: the adapter
                        // reads that header by the port's allow list.
                        // Its value goes with the body it now rides.
                        // It is set in place, in the case the origin
                        // sent it, as the answer's headers are matched
                        // apart from case where the gate lets them
                        // through; one that came absent is left absent.
                        let length = body.len().to_string();
                        for (k, v) in answer.headers.iter_mut() {
                            if k.eq_ignore_ascii_case("content-length") {
                                *v = length.clone();
                            }
                        }
                        answer.body = body;
                    }
                    Checked::Refused { why } => {
                        // The whole answer goes: the adapter gets the refusal
                        // and never the answer, and the line names the count
                        // alone, no id and no name of another repository. The
                        // refusal takes `secret`, the port's one rule for an
                        // answer the host holds back, though the port's own
                        // words for it are a secret the host keeps: the host
                        // keeps a held answer back whatever its content was,
                        // and the gate's record says refused as the adapter
                        // was told.
                        eprintln!("adapter[{}]: {why}", self.instance);
                        self.gate.hold_answer(wh::Rule::Secret);
                        out = Err(wh::Error::RefusedAfterSend(wh::Rule::Secret));
                    }
                }
            }
        }
        out
    }
}

impl shim::Sinks for Data {
    /// A sink's request answers from the gate's streaming path: the 200
    /// body goes into the caller's writer as it comes, held back and
    /// checked for a secret byte by byte, and the record counts what was
    /// passed on. No persisted answer is looked for: a sink is asked for
    /// a file of the supplier's, which no shipped answer holds.
    fn request_sink(
        &mut self,
        req: wh::Outbound,
        limit: u64,
        into: &mut dyn std::io::Write,
    ) -> Result<wh::Answer, wh::Error> {
        self.limit = None;
        if self.late {
            return Err(wh::Error::Timeout(w::Sent::No));
        }
        // The class of the row walls the stream: only a row the table
        // plans as a download goes out as bytes, the row's expect size
        // holds those bytes so a longer answer ends the call and leaves
        // no file, and the row's own accept is the accept that goes out
        // (10.2, tehas-app/tehas-factory#5557). A request of no such row
        // is refused as one off the call's routes, before its first byte.
        let Some((accept, size)) = self.download(&req) else {
            return Err(wh::Error::Refused(wh::Rule::Route));
        };
        let limit = limit.min(size);
        let mut req = req;
        req.headers
            .retain(|(k, _)| !k.eq_ignore_ascii_case("accept"));
        req.headers.push(("accept".to_string(), accept));
        let before = self.gate.records().len();
        let out = self.gate.request_sink(req, limit, into);
        if self.gate.records()[before..]
            .iter()
            .any(|r| left_host(&r.decision))
        {
            self.asked = true;
        }
        for line in self.told(before) {
            eprintln!("adapter[{}]: {line}", self.instance);
        }
        out
    }
}

impl Data {
    /// The download row of the call in flight the request fits: its
    /// accept and expect size (`Table::download`).
    fn download(&self, req: &wh::Outbound) -> Option<(String, u64)> {
        let call = self.entered.as_deref()?;
        self.table
            .as_ref()?
            .download(call, &req.origin, &req.method, &req.path)
    }

    /// The operator's lines of the upstream path's causes among the
    /// gate's records from `from` on, one per change of cause, in the
    /// host's own words: the port method and the origin's id, never a
    /// query, a header value or a word the upstream wrote.
    fn told(&mut self, from: usize) -> Vec<String> {
        let mut lines = Vec::new();
        for r in self.gate.records().get(from..).unwrap_or_default() {
            if let Decision::Failed(Fault::Upstream(_, cause)) = r.decision {
                if self.told != Some(cause) {
                    self.told = Some(cause);
                    lines.push(format!("{} {}: {cause}", r.call, r.origin));
                }
            }
        }
        lines
    }
}

impl wb::Host for Data {
    fn read(&mut self, file: w::Sum, at: u32, len: u32) -> Result<Vec<u8>, w::Outcome> {
        wb::Host::read(&mut self.files, file, at, len)
    }
}

impl wl::Host for Data {
    fn log(&mut self, line: String) {
        if self.logged < LOG_LIMIT {
            self.logged = self.logged.saturating_add(line.len() as u64 + 1);
            eprintln!("adapter[{}]: {line}", self.instance);
        }
    }
}

impl Given for Data {
    fn files(&mut self) -> &mut Files {
        &mut self.files
    }

    /// The shim names the port method it enters and the call's typed
    /// values: the entry begins the gate with that method's call from the
    /// table, to end by the same bound (`Data::enter`).
    fn bounded(&mut self, end: At, call: Option<(&str, Values<'_>)>) {
        self.enter(call, end);
    }

    /// The credential export enters while its armed gate call stands:
    /// every part of `Data::enter` but the endings of the gate and its
    /// new begin, so the armed call of the credential ports reaches its
    /// answer (`Given::bounded_export`, tehas-app/tehas-factory#5533).
    fn bounded_export(&mut self, end: At) {
        self.enter_export_bound(end);
    }

    /// The comment-edit entry alone brings the factory's own account id:
    /// the gate takes it as the call begins, for the rule that holds a
    /// comment write to the author the site's answer named.
    fn owner(&mut self, bot: Option<std::num::NonZeroU64>) {
        self.owner = bot;
    }

    /// The shim says whether the handle the entry comes on is a
    /// stranger's: every call of it then begins with no credential and
    /// no writes, whatever call the table named (`Data::enter`).
    fn stranger(&mut self, bare: bool) {
        self.stranger = bare;
    }

    /// A merge-as that named what is not the branch it was to delete is a
    /// line of the log: the caller hears only that the answer is unread.
    fn misnamed(&mut self, no: p::ChangeNo, why: &Misnamed) {
        eprintln!("adapter[{}]: {}", self.instance, misnamed_line(no, why));
    }

    /// The host's own reading of the standing pair of the call in
    /// flight, from the rows of the vetted entry and the words the gate
    /// proved: the component's word of the level and the account rides
    /// no row here. An argument that speaks no account number reads no
    /// pair: a refusal, never a silence dressed as a result
    /// (tehas-app/tehas-factory#5243). Where the caller asked under a
    /// login, the rows answer that login too, letter case aside
    /// (tehas-app/tehas-factory#5587).
    fn standing_read(&self, asked: &str, login: Option<&str>) -> Option<shim::StandingRead> {
        let Ok(asked) = asked.parse::<u64>() else {
            return Some(shim::StandingRead::Missing);
        };
        let taken = self.gate.credential_taken()?;
        let reach = self.table.as_ref()?.reach.as_ref()?;
        Some(shim::standing_of(
            reach,
            taken,
            asked,
            login,
            self.gate.credential_unread(),
        ))
    }

    fn made_request(&self) -> bool {
        self.asked
    }

    fn ends_by(&self) -> Option<At> {
        self.until
    }

    fn remote_hosts(&self) -> Vec<String> {
        if let Some(why) = self.remote_refused {
            // The refusal is the shim's own rule, judged where it holds
            // a remote to the site's hosts: this pass names none, so no
            // remote holds, none is fetched or pushed, and the line
            // names the cause as the held table's reason does (#5412).
            eprintln!("adapter[{}]: {why}", self.instance);
            return Vec::new();
        }
        self.hosts.clone()
    }
}

/// The instant the wall clock reads `at`, now where that has passed.
fn instant_of(at: At) -> Instant {
    let then = UNIX_EPOCH + Duration::from_secs(u64::try_from(at.secs()).unwrap_or(0));
    Instant::now()
        + then
            .duration_since(SystemTime::now())
            .unwrap_or(Duration::ZERO)
}

/// The wall clock, seconds since the epoch.
fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// The limits of one instance's run (10.9), what the store asks before it
/// lets the component grow or make anything: the linear memories of the
/// instance together hold to [`MEMORY`], a growth past it refused and the
/// component trapped where it asked, and the counts of memories, tables,
/// table elements and core instances are the [`StoreLimits`] this wraps,
/// [`MEMORIES`], [`TABLES`] of [`TABLE_ELEMENTS`] and [`INSTANCES`].
impl ResourceLimiter for Data {
    fn memory_growing(
        &mut self,
        current: usize,
        desired: usize,
        _maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        // A growth asked again of the same memory asks of a `current`
        // that already tells in the growth before it: only the ask's own
        // bytes join the count here.
        self.pending = None;
        let grown = desired.saturating_sub(current);
        if self.mem_bytes.saturating_add(grown) > MEMORY {
            return Ok(false);
        }
        self.mem_bytes = self.mem_bytes.saturating_add(grown);
        self.pending = Some(grown);
        Ok(true)
    }

    fn memory_grow_failed(&mut self, _error: wasmtime::Error) -> wasmtime::Result<()> {
        // The growth the last question allowed did not happen: its bytes
        // go back once, and the next question starts from the truth. A
        // failure with no open growth of its own leaves the count as it
        // was.
        if let Some(grown) = self.pending.take() {
            self.mem_bytes = self.mem_bytes.saturating_sub(grown);
        }
        Ok(())
    }

    fn table_growing(
        &mut self,
        current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        self.limits.table_growing(current, desired, maximum)
    }

    fn table_grow_failed(&mut self, error: wasmtime::Error) -> wasmtime::Result<()> {
        self.limits.table_grow_failed(error)
    }

    fn instances(&self) -> usize {
        self.limits.instances()
    }

    fn tables(&self) -> usize {
        self.limits.tables()
    }

    fn memories(&self) -> usize {
        self.limits.memories()
    }
}

impl AsMut<dyn ResourceLimiter> for Data {
    fn as_mut(&mut self) -> &mut (dyn ResourceLimiter + 'static) {
        self
    }
}

/// The engine of the host and its one component, compiled once at start
/// (10.9: the engine and module are precompiled for each instance, not
/// compiled per pass). A component that will not read or compile is kept
/// as why, and the host serves without one.
pub struct Runtime {
    engine: Engine,
    component: Option<Arc<Component>>,
    why: Option<String>,
    plugin: String,
    instance: String,
    /// The hosts the site serves, as far as the host knows them: a
    /// remote crosses only a URL whose host is one of them, or of a
    /// granted origin (10.7).
    site_hosts: Vec<String>,
    /// The installed adapter's route table, loaded: None where none is
    /// installed beside the component.
    table: Option<Arc<Table>>,
    /// The repository the instance's setting gives, where it gives one:
    /// the words the host names each instance of its component with,
    /// once, before the instance's first call (`instance`).
    repository: Option<String>,
    /// Whether the component carries the site's naming export: the line
    /// the host draws between a copy built under the confinement
    /// promise, whose code host remote it refuses when the setting
    /// named no repository (tehas-app/tehas-factory#5412), and one
    /// built before it, which keeps its passage. False for a component
    /// that never read or compiled: a held adapter answers no remote.
    names: bool,
    /// The release's words the runtime was opened on: the pin and the
    /// default entries. The direct wire of a served host is made from
    /// these, the same words the table was loaded against, so the wire
    /// and the table can never come from two releases.
    release: (String, Vec<u8>),
}

/// The route table beside `component`, at the path of its release's
/// `dist/` there, and the operations beside it, or why the adapter is
/// held: no routes file stands beside the component, so the three files
/// do not stand beside each other (H14), a file is a link or past the cap
/// vetting reads it to, the release's pin and entries do not give the
/// one adapter entry they owe, the file is not of the routes hash that
/// entry holds, the entry grants nothing to hold the table's origins and
/// documents to, the table does not fit the entry's reach or is refused
/// (`Table::load`), or the table binds the instance's word and the
/// instance told none (`repository_of`). `component_sha` is the sha256 of
/// the installed component's own bytes. The host holds an installed
/// routes file to the routes hash of the default entry the release ships
/// for the adapter's plugin, and the installed component to the sha256
/// the release's pin names: the instance's own vetted entry sits in the
/// state store the unit hides from this process (10.5), so the release's
/// entry and pin are the host's source, and a component or an installed
/// plugin that is not theirs holds the adapter with a named reason.
fn table_beside(
    component: &Path,
    repository: Option<&str>,
    release: &Release<'_>,
    component_sha: &str,
) -> Result<(Table, String), String> {
    use tehas_core::file::{read_regular, ReadError};
    let dir = component.parent().unwrap_or(Path::new("/"));
    let refused = |why: String| format!("the route table is refused: {why}");
    let read = |name: &str| {
        let cap = dist::read_max(name);
        match read_regular(&dir.join(name), cap) {
            Ok((bytes, _)) => Ok(Some(bytes)),
            Err(ReadError::Io(e)) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(ReadError::Io(e)) => Err(refused(format!("{name} does not read: {e}"))),
            Err(ReadError::NotRegular) => Err(refused(format!("{name} is not a regular file"))),
            Err(ReadError::Replaced) => Err(refused(format!("{name} was replaced as it was read"))),
            Err(ReadError::TooLarge) => {
                Err(refused(format!("{name} is past its cap of {cap} bytes")))
            }
        }
    };
    // H14: the routes file, the operations beside it and the component
    // stand together or the adapter is held. "No routes file, no hold"
    // ended: a component installed alone asks the host to send with no
    // table, no reach and no words to hold it to.
    let Some(routes) = read(routes::ROUTES)? else {
        return Err(refused(format!(
            "{} is not installed beside the component: the release's files must stand together",
            routes::ROUTES
        )));
    };
    // The release's one adapter entry: the words the load reads. Its
    // label, its reach and its operations are held at the acceptance of
    // the entry; the load reads these and nothing else beside the files.
    let pin = AdapterPin::parse(release.pin).map_err(refused)?;
    let defaults = tehas_core::plugin::vetted::parse_defaults(release.defaults).map_err(refused)?;
    let one = tehas_core::plugin::vetted::default_adapter(&defaults, &pin).map_err(refused)?;
    let (vetted, _) =
        release_routes_sha256(release.pin, release.defaults, component_sha).map_err(refused)?;
    if tehas_core::sum::sha256_hex(&routes) != vetted {
        return Err(refused(format!(
            "{}: not the route table of the vetted entry's sha256",
            routes::ROUTES
        )));
    }
    let entry = FromEntry::of(&one.entry).map_err(refused)?;
    if repository.is_some_and(|r| !tehas_core::release::repo_ok(r)) {
        return Err(refused("TEHAS_REPO is not owner/name".to_string()));
    }
    let operations = read(operations::OPERATIONS)?;
    let table = Table::load(&routes, operations.as_deref(), &entry, repository).map_err(refused)?;
    if table.uses_instance {
        repository_of(repository).map_err(refused)?;
    }
    Ok((table, one.plugin.clone()))
}

/// The instance's repository a route table that binds its word is loaded
/// for: the existing setting `TEHAS_REPO`, as the host's environment
/// gives it (`Config::repo`). The table's calls name it, the owner and
/// name of every route the reach's roots bind (10.3: the repository is
/// the host's), so a host with such a table and none, or one that is not
/// `owner/name`, holds the adapter with that reason, and nothing is sent.
/// A table that binds no instance word loads and serves with none told.
fn repository_of(repository: Option<&str>) -> Result<&str, String> {
    match repository {
        None => Err(
            "TEHAS_REPO is not set: the route table's calls name the instance's repository"
                .to_string(),
        ),
        Some(r) if !tehas_core::release::repo_ok(r) => {
            Err("TEHAS_REPO is not owner/name".to_string())
        }
        Some(r) => Ok(r),
    }
}

/// The site's naming export, as a component's own type names it: the
/// word the shim asks raw when it names an instance, and the word a
/// copy built before the naming does not carry (tehas-app/
/// tehas-factory#4899).
const NAMING: &str = "configure-instance";

/// Whether the component's type carries the site's naming export: the
/// host's read of the promise a copy was built under. The name is asked
/// of the interface instances the world exports, so the read needs no
/// word of the site's own name; the shim asks that raw when it speaks
/// (`name_repository`).
fn carries_naming(component: &Component, engine: &Engine) -> bool {
    use wasmtime::component::types::ComponentItem;
    component.component_type().exports(engine).any(|(_, item)| {
        matches!(&item.ty, ComponentItem::ComponentInstance(site)
            if site.get_export(engine, NAMING).is_some())
    })
}

/// The reason a code host remote is refused for a copy that carries the
/// naming export and an instance that named no repository
/// (tehas-app/tehas-factory#5412): the confinement of the remote cannot
/// rest on a forgotten setting, so a pass given no project answers no
/// remote. The words name the setting as the cause and echo no value of
/// it, as the held table's reason does (the pin precedent, tehas-app/
/// tehas-factory#4286).
const UNNAMED_REMOTE: &str = "TEHAS_REPO names no repository: the code host remote is refused";

impl Runtime {
    /// The runtime of the component at `component` of the instance
    /// `instance` for the gate's records, whose site serves the hosts
    /// `site_hosts`, for the instance whose repository, `owner/name`, is
    /// `repository`: `TEHAS_REPO`, as the host's config reads it
    /// (`Config::repo`). The release `release` gives the words: the
    /// plugin's name is the one adapter entry at the pin's commit, the
    /// table beside the component is held to that entry's routes hash and
    /// the component to the sha256 the pin names, before any byte of it
    /// is compiled. Where the entry or its files are not the release's,
    /// the adapter is held with the named reason and no byte runs.
    pub fn open(
        component: &Path,
        instance: &str,
        site_hosts: &[String],
        repository: Option<&str>,
        release: &Release<'_>,
    ) -> Result<Runtime, String> {
        let mut config = wasmtime::Config::new();
        config.wasm_component_model(true);
        // Nothing of a component's run is unbounded (10.9): the shim arms
        // every entry with the call's deadline, the epoch cuts the
        // component there, and this ticker is the clock that reaches the
        // deadline. One thread for the engine's life, one stride each;
        // the process ends with the host's.
        config.epoch_interruption(true);
        // A memory of custom page sizes is the one wasmtime tells a failed
        // growth of without asking the limiter first, which the summed
        // count of [`MEMORY`] does not read: such memories stay off.
        config.wasm_custom_page_sizes(false);
        let engine = Engine::new(&config).map_err(|why| format!("no engine: {why}"))?;
        let tick = engine.clone();
        std::thread::spawn(move || loop {
            tick.increment_epoch();
            std::thread::sleep(shim::TICK);
        });
        // The bytes are hashed as they are read, and the route table's
        // checks run before any of them is given to the engine: the
        // release holds the installed component to the sha256 it pins,
        // and a component that is not the pinned one is held before its
        // bytes are ever compiled. The plugin's name is the release's
        // alone, the one adapter entry at the pin's commit: where the
        // entry does not read, or is not the one the pin owes, the
        // adapter is held with that reason and no byte runs.
        let (made, why, table, plugin, names) = match std::fs::read(component) {
            Err(e) => (
                None,
                Some(format!("the component does not read: {e}")),
                None,
                String::new(),
                false,
            ),
            Ok(bytes) => {
                let sha = tehas_core::sum::sha256_hex(&bytes);
                match table_beside(component, repository, release, &sha) {
                    Err(held) => (None, Some(held), None, String::new(), false),
                    Ok((table, name)) => match Component::new(&engine, bytes) {
                        Ok(compiled) => {
                            let names = carries_naming(&compiled, &engine);
                            (
                                Some(Arc::new(compiled)),
                                None,
                                Some(Arc::new(table)),
                                name,
                                names,
                            )
                        }
                        Err(why) => (
                            None,
                            Some(format!("the component does not compile: {why}")),
                            None,
                            String::new(),
                            false,
                        ),
                    },
                }
            }
        };
        give_back();
        Ok(Runtime {
            engine,
            component: made,
            why,
            plugin,
            instance: instance.to_string(),
            site_hosts: site_hosts.to_vec(),
            table,
            repository: repository.map(str::to_string),
            names,
            release: (release.pin.to_string(), release.defaults.to_vec()),
        })
    }

    /// Why there is no component, where there is none.
    pub fn held(&self) -> Option<&str> {
        self.why.as_deref()
    }
}

/// Gives the memory the compiler freed back to the system, once: glibc
/// keeps it for the process, about 60 MB with the pinned component
/// (tehas-app/tehas-factory#5897). No dependency of the host has a safe
/// call for it. Another libc has no such call and goes on without.
fn give_back() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: malloc_trim may be called at any time, from any thread. It
    // takes each arena's own lock and moves or frees nothing in use.
    unsafe {
        libc::malloc_trim(0);
    }
}

/// The release's words as a law gives them, for [`Runtime::open_held`].
#[cfg(test)]
pub enum Held {
    /// The pin and default entries of the laws' own release, whole.
    Pinned {
        /// The text of `api/adapter/component.pin`.
        pin: String,
        /// The bytes of `api/plugins-default`.
        defaults: Vec<u8>,
    },
    /// The release rewritten to the laws': the routes file held to this
    /// sha256, the component to its own, the entry to this reach.
    Hash {
        /// The sha256 the entry gives the installed routes file.
        sha: String,
        /// The reach the entry holds. Boxed: the reach is far larger
        /// than the words beside it, and the variants share one size.
        reach: Box<tehas_ports::Reach>,
    },
    /// The pin's entry with its reach read from the vetted entry that
    /// stands beside the checkout: the credential laws stand the
    /// published files as they ship, over the very entry the vetting
    /// tool wrote from the pinned release. The routes file, the
    /// operations and every other word of the entry stay the
    /// release's own (tehas-app/tehas-factory#5533).
    Rig {
        /// The reach the entry stands under: the tree's own.
        reach: Box<tehas_ports::Reach>,
    },
}

#[cfg(test)]
impl Runtime {
    /// The runtime of the laws that install their own files beside the
    /// component: the release is rewritten to them, the pin to the
    /// installed component's sha256 and the entry to the routes file's,
    /// to the laws' reach and to every operation of the laws' list, so
    /// the production path of `open` runs on words a law chose. With no
    /// routes file installed the entry gets a hash none can answer, and
    /// the hold of H14 falls where it must.
    pub fn open_for(
        component: &Path,
        instance: &str,
        site_hosts: &[String],
        repository: Option<&str>,
        reach: &tehas_ports::Reach,
    ) -> Result<Runtime, String> {
        let routes = std::fs::read(component.with_file_name("routes.json")).or_else(|_| {
            std::fs::read(
                component
                    .parent()
                    .unwrap_or(Path::new("/"))
                    .join("dist/routes.json"),
            )
        });
        let routes_sha = match &routes {
            Ok(bytes) => tehas_core::sum::sha256_hex(bytes),
            Err(_) => "0".repeat(64),
        };
        let bytes = std::fs::read(component).unwrap_or_default();
        let (pin, defaults) = laws_release(&bytes, &routes_sha, reach);
        Runtime::open(
            component,
            instance,
            site_hosts,
            repository,
            &Release {
                pin: &pin,
                defaults: &defaults,
            },
        )
    }

    /// The runtime of the laws that hold the release's words themselves:
    /// [`Held::Pinned`] opens on the pin and entries the law writes,
    /// [`Held::Hash`] on the release rewritten to one routes hash and one
    /// reach, as [`Runtime::open_for`] does.
    pub fn open_held(
        component: &Path,
        instance: &str,
        site_hosts: &[String],
        repository: Option<&str>,
        held: Held,
    ) -> Result<Runtime, String> {
        match held {
            Held::Pinned { pin, defaults } => Runtime::open(
                component,
                instance,
                site_hosts,
                repository,
                &Release {
                    pin: &pin,
                    defaults: &defaults,
                },
            ),
            Held::Rig { reach } => {
                let (pin, defaults) = rig_release(&reach);
                Runtime::open(
                    component,
                    instance,
                    site_hosts,
                    repository,
                    &Release {
                        pin: &pin,
                        defaults: &defaults,
                    },
                )
            }
            Held::Hash { sha, reach } => {
                let bytes = std::fs::read(component).unwrap_or_default();
                let (pin, defaults) = laws_release(&bytes, &sha, &reach);
                Runtime::open(
                    component,
                    instance,
                    site_hosts,
                    repository,
                    &Release {
                        pin: &pin,
                        defaults: &defaults,
                    },
                )
            }
        }
    }

    /// The runtime of the laws that ask no table: the component compiled,
    /// the instance named, no release read and no table loaded. A law of
    /// the table goes through [`Runtime::open_for`], which reads the
    /// release as the host's program does. It carries no release words,
    /// so the served path's direct wire holds on it like on a release
    /// that does not read: these laws serve through a made site.
    pub fn open_plain(
        component: &Path,
        instance: &str,
        site_hosts: &[String],
        repository: Option<&str>,
    ) -> Result<Runtime, String> {
        let engine = laws_engine()?;
        let bytes =
            std::fs::read(component).map_err(|e| format!("the component does not read: {e}"))?;
        let compiled = Component::new(&engine, bytes)
            .map_err(|why| format!("the component does not compile: {why}"))?;
        let names = carries_naming(&compiled, &engine);
        Ok(Runtime {
            engine,
            component: Some(Arc::new(compiled)),
            why: None,
            plugin: "p".to_string(),
            instance: instance.to_string(),
            site_hosts: site_hosts.to_vec(),
            table: None,
            repository: repository.map(str::to_string),
            names,
            release: (String::new(), Vec::new()),
        })
    }
}

/// The engine of the laws' runtime: the making of [`Runtime::open`]'s,
/// with its ticker.
#[cfg(test)]
fn laws_engine() -> Result<Engine, String> {
    let mut config = wasmtime::Config::new();
    config.wasm_component_model(true);
    config.epoch_interruption(true);
    config.wasm_custom_page_sizes(false);
    let engine = Engine::new(&config).map_err(|why| format!("no engine: {why}"))?;
    let tick = engine.clone();
    std::thread::spawn(move || loop {
        tick.increment_epoch();
        std::thread::sleep(shim::TICK);
    });
    Ok(engine)
}

/// The pin and default entries rewritten to the laws' installed bytes:
/// the pin's component sha and the entry's wasm hash become the
/// component's own, its routes hash the given one, and the entry gains
/// the label, the reach and the operations a default adapter's entry
/// must hold. The operations are the laws' whole list, each by the sha256
/// the laws' list gives it.
#[cfg(test)]
fn laws_release(wasm: &[u8], routes_sha: &str, reach: &tehas_ports::Reach) -> (String, Vec<u8>) {
    use tehas_core::features::AdapterPin;
    let real = AdapterPin::parse(COMPONENT_PIN).expect("the pin reads");
    let sha = tehas_core::sum::sha256_hex(wasm);
    let pin = COMPONENT_PIN.replace(real.component.as_str(), &sha);
    let mut all: serde_json::Value =
        serde_json::from_slice(DEFAULT_ENTRIES).expect("the default entries are JSON");
    let entry = all["entries"][0]["entry"]
        .as_object_mut()
        .expect("the entry is an object");
    entry["routes_sha256"] = serde_json::json!(routes_sha);
    entry["wasm"]["dist/wasm/adapter.wasm"]["sha256"] = serde_json::json!(&sha);
    entry.insert("label".to_string(), serde_json::json!("adapter"));
    entry.insert(
        "operations".to_string(),
        serde_json::to_value(table_tests::all_ops()).expect("the list writes"),
    );
    entry.insert(
        "origins".to_string(),
        serde_json::to_value(table_tests::laws_origins()).expect("the origins write"),
    );
    entry["git_root"] = serde_json::Value::Null;
    entry.insert(
        "reach".to_string(),
        serde_json::to_value(reach).expect("the reach writes"),
    );
    (pin, all.to_string().into_bytes())
}

/// The release of the credential laws' rig: the pin's own words stand
/// as they ship, the entry's reach alone replaced by the marked copy's.
/// Where the shipped files hold, they hold: the routes file, the
/// operations, the origins and the digests are the release's own, read
/// from `api/plugins-default` and the staged release beside it
/// (tehas-app/tehas-factory#5533).
#[cfg(test)]
fn rig_release(reach: &tehas_ports::Reach) -> (String, Vec<u8>) {
    let mut all: serde_json::Value =
        serde_json::from_slice(DEFAULT_ENTRIES).expect("the default entries are JSON");
    let entry = all["entries"][0]["entry"]
        .as_object_mut()
        .expect("the entry is an object");
    entry.insert(
        "reach".to_string(),
        serde_json::to_value(reach).expect("the reach writes"),
    );
    (COMPONENT_PIN.to_string(), all.to_string().into_bytes())
}

/// The world's imports, which the component may ask and nothing else:
/// the host's loader holds that rule of the component itself
/// (`imports::check`, whose use joins the gate's vetting of the entry).
fn link(linker: &mut Linker<Data>) -> wasmtime::Result<()> {
    wh::add_to_linker::<_, HasSelf<_>>(linker, |d| d)?;
    wb::add_to_linker::<_, HasSelf<_>>(linker, |d| d)?;
    wl::add_to_linker::<_, HasSelf<_>>(linker, |d| d)?;
    Ok(())
}

/// One pass's instance of the adapter: its store, its imports linked, the
/// host's links for the board the adapter leaves to the host.
pub fn instance(rt: &Runtime, desk: &Desk, way: Option<Way>) -> Result<Adapter<Data>, String> {
    // Given no way out at all, the pass gets the direct wire of no
    // entry: it dials nothing, as the pass of a held adapter must.
    let way = way.unwrap_or_else(|| Way::Direct(direct::Direct::empty()));
    let data = Data::new(
        &rt.plugin,
        &rt.instance,
        rt.table.clone(),
        &rt.site_hosts,
        desk.clone(),
        way,
    )?;
    mount(rt, data, desk)
}

/// The pass over the host's data, made however the data was made: the
/// store, the imports linked, the host's links for the board the
/// adapter leaves to the host, and the naming of the instance. The
/// desk of the credential laws mounts its own data here, so its pass
/// is the production pass with the wire only exchanged
/// (tehas-app/tehas-factory#5533).
fn mount(rt: &Runtime, mut data: Data, desk: &Desk) -> Result<Adapter<Data>, String> {
    let component = rt
        .component
        .as_ref()
        .ok_or_else(|| rt.held().unwrap_or("no component").to_string())?;
    let mut linker = Linker::new(&rt.engine);
    link(&mut linker).map_err(|why| why.to_string())?;
    // The words are split only here, where the setting's one word
    // becomes the two the world asks for: owner and name, where the
    // setting gives a repository the release's rules would have. None
    // for the absent setting, the malformed one, and the one that
    // splits to nothing.
    let words = rt
        .repository
        .as_deref()
        .filter(|repo| tehas_core::release::repo_ok(repo))
        .and_then(|repo| repo.split_once('/'))
        .map(|(owner, name)| p::InstanceWords {
            owner: owner.to_string(),
            name: name.to_string(),
        });
    if rt.names && words.is_none() {
        // A copy that carries the naming export promised the remote
        // confinement, so the pass that was named no project holds no
        // remote to anything and is refused with the named reason: the
        // confinement cannot rest on a forgotten setting (tehas-app/
        // tehas-factory#5412). A copy built before the naming carries
        // no such promise: none is named for that, and its remote
        // passage stays as it was.
        data.remote_refused = Some(UNNAMED_REMOTE);
    }
    let store = Store::new(&rt.engine, data);
    // The adapter host reads no state store: the links and the bot id are
    // the caller's, carried with its calls and read through the desk, and
    // the caller holds the pin over the socket.
    let adapter = Adapter::new(store, component, &linker, desk.links(), None, desk.bot())
        .map_err(|why| format!("the adapter does not answer: {why}"))?;
    // The naming of the instance: the host says the one repository this
    // component serves to the site once, with the words the instance's
    // setting gives, before the instance's first call. A copy built
    // before the naming hears nothing and serves as it did; a setting
    // that gives no repository names none, and the load stands: the
    // refusal is the remote's alone.
    if let Some(words) = &words {
        p::Site::configure_instance(&adapter, words);
        // The naming goes over no socket, so the record's line for it is
        // written here. It sends no request and the host reads no meter
        // at mount (that would be one more call into the component): 0.
        if let Some(live) = rt.names.then(live_record).flatten() {
            live.line(now_secs(), ["site", "configure-instance", "mount", "ok"], 0);
        }
    }
    Ok(adapter)
}

/// The record the word names now. Under test the read takes a share of
/// the laws' lock, so it never reads the word a law set for its own
/// record (host/live_calls_lock.rs).
fn live_record() -> Option<record::Live> {
    #[cfg(test)]
    let _share = live_calls_lock::reading();
    record::Live::opened()
}

/// What every connection of every socket is answered with, beside the
/// site: the host's minter and, where the host is the settings row's,
/// its side of the credential port (#5179).
struct HostAnswers {
    mint: Arc<CycleMint>,
    cred: Option<Arc<dyn CredentialHost>>,
}

/// One place of a count a connection holds, freed when the connection's
/// thread ends, however it ends.
struct Slot(Arc<AtomicUsize>);

/// One count a connection takes a place of: the host's whole
/// ([`MAX_LIVE`]), the shared places ([`MAX_SHARED`]), a kept socket's
/// own place ([`KEPT_EACH`]), or a socket's own bound ([`MAX_CYCLE`],
/// [`MAX_AGENT`], [`MAX_GATE`]). `what` names it in the line of a refusal.
#[derive(Clone)]
struct Count {
    held: Arc<AtomicUsize>,
    most: usize,
    what: &'static str,
}

/// The counts of the host, one of each for all its listeners: a socket
/// bound twice, as the MCP server's is, holds its places once.
struct Counts {
    live: Count,
    shared: Count,
    /// The kept place of each socket of [`sockets::KEEPERS`], in its order.
    kept: [Count; 3],
    cycle: Count,
    agent: Count,
    /// The plugin gate's own bound: it answers the web, and without one
    /// the web would take every shared place.
    gate: Count,
}

/// What a connection on one socket takes a place of: its socket's own
/// kept place and the whole where it keeps one and that place is free,
/// else every count of `past`, its own bound first and the whole last.
struct Places {
    kept: Option<[Count; 2]>,
    past: Vec<Count>,
}

impl Counts {
    fn new() -> Counts {
        let count = |most, what| Count {
            held: Arc::new(AtomicUsize::new(0)),
            most,
            what,
        };
        let kept = |what| count(KEPT_EACH, what);
        Counts {
            live: count(MAX_LIVE, "instances of the host"),
            shared: count(MAX_SHARED, "shared places"),
            kept: [
                kept("kept place of the dispatcher"),
                kept("kept place of the console"),
                kept("kept place of MCP"),
            ],
            cycle: count(MAX_CYCLE, "connections of the cycles"),
            agent: count(MAX_AGENT, "connections of the agent"),
            gate: count(MAX_GATE, "connections of the plugin gate"),
        }
    }

    /// The places a connection on `socket` takes: a socket that keeps a
    /// place takes its own first, and past it a shared one, as every
    /// other socket does beside its own bound. No socket takes the kept
    /// place of another.
    fn of(&self, socket: sockets::Serve) -> Places {
        let kept = sockets::KEEPERS
            .iter()
            .position(|keeper| socket.caller() == Some(*keeper))
            .map(|at| [self.kept[at].clone(), self.live.clone()]);
        let mut past = Vec::with_capacity(3);
        match socket.caller() {
            None => past.push(self.agent.clone()),
            Some(sockets::Socket::Cycle) => past.push(self.cycle.clone()),
            Some(sockets::Socket::PluginGate) => past.push(self.gate.clone()),
            Some(_) => {}
        }
        past.push(self.shared.clone());
        past.push(self.live.clone());
        Places { kept, past }
    }
}

// One kept count for each keeper, in the socket table's order.
const _: () = assert!(sockets::KEEPERS.len() == 3);

/// Take the places of `places`: the socket's own kept place where it
/// has one free, else one place of each of its other counts, or none:
/// past the first count that is full the places taken are given back
/// and that count is named.
fn take(places: &Places) -> Result<Vec<Slot>, &Count> {
    if let Some(kept) = &places.kept {
        if let Ok(slots) = take_each(kept) {
            return Ok(slots);
        }
    }
    take_each(&places.past)
}

/// One place of each of `counts`, or none.
fn take_each(counts: &[Count]) -> Result<Vec<Slot>, &Count> {
    let mut slots = Vec::with_capacity(counts.len());
    for count in counts {
        if count.held.fetch_add(1, Ordering::Relaxed) >= count.most {
            count.held.fetch_sub(1, Ordering::Relaxed);
            return Err(count);
        }
        slots.push(Slot(count.held.clone()));
    }
    Ok(slots)
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

/// The pause after a passing accept error, before the listener accepts
/// again. A short pause keeps a busy host from spinning while its
/// descriptors or memory are scarce.
const ACCEPT_BACKOFF: Duration = Duration::from_millis(50);

/// Waits out [`ACCEPT_BACKOFF`]: the pause every listener of the program takes.
pub fn accept_pause() {
    std::thread::sleep(ACCEPT_BACKOFF);
}

/// The accept errors a busy host passes with a name: a connection gone
/// before it was taken, and the shortages of descriptors, buffers and
/// memory. An interrupt is handled separately, without a line or pause.
const ACCEPT_PASSES: [(rustix::io::Errno, &str); 5] = [
    (rustix::io::Errno::CONNABORTED, "ECONNABORTED"),
    (rustix::io::Errno::MFILE, "EMFILE"),
    (rustix::io::Errno::NFILE, "ENFILE"),
    (rustix::io::Errno::NOBUFS, "ENOBUFS"),
    (rustix::io::Errno::NOMEM, "ENOMEM"),
];

/// The named pass of one accept error, or none when the error cannot
/// pass and the listener must end.
fn accept_pass(e: &std::io::Error) -> Option<&'static str> {
    let code = e.raw_os_error()?;
    ACCEPT_PASSES
        .iter()
        .find(|(errno, _)| errno.raw_os_error() == code)
        .map(|(_, name)| *name)
}

/// How often a continuing accept failure is told again.
const ACCEPT_REPORT_INTERVAL: Duration = Duration::from_secs(60);

/// The line and count kept for one accept error name during a shortage.
struct AcceptFailure {
    last_line: Option<Instant>,
    since_line: usize,
}

/// Accept and serve until the accept gives back an error that cannot
/// pass. The accept and the pause after a passing error are arguments, so a
/// law can make a listener fail once and then serve, and count the pauses
/// without a clock; the caller ends on the returned error.
pub fn accept_loop<T>(
    accept: impl FnMut() -> std::io::Result<T>,
    serve: impl FnMut(T),
    pause: impl FnMut(),
) -> std::io::Result<()> {
    let mut err = std::io::stderr();
    accept_loop_with(accept, serve, pause, Instant::now, &mut err)
}

/// The accept loop with its clock and lines supplied by the caller. A
/// failing name is told at once, then at most once a minute; a taken
/// connection tells how long the shortage lasted and resets every name.
fn accept_loop_with<T>(
    mut accept: impl FnMut() -> std::io::Result<T>,
    mut serve: impl FnMut(T),
    mut pause: impl FnMut(),
    mut now: impl FnMut() -> Instant,
    err: &mut dyn std::io::Write,
) -> std::io::Result<()> {
    let mut first_failure = None;
    let mut failures = std::collections::HashMap::new();
    loop {
        match accept() {
            Ok(stream) => {
                if let Some(first) = first_failure.take() {
                    let elapsed = now().saturating_duration_since(first);
                    let _ = writeln!(
                        err,
                        "adapter: accept: socket accepts again after {elapsed:?} since the first failure"
                    );
                    failures.clear();
                }
                serve(stream);
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => {
                let Some(name) = accept_pass(&e) else {
                    return Err(e);
                };
                let at = now();
                if first_failure.is_none() {
                    first_failure = Some(at);
                }
                let failure = failures.entry(name).or_insert(AcceptFailure {
                    last_line: None,
                    since_line: 0,
                });
                match failure.last_line {
                    None => {
                        let _ = writeln!(err, "adapter: accept: {name}: {e}; accepting again");
                        failure.last_line = Some(at);
                    }
                    Some(last) => {
                        failure.since_line += 1;
                        if at.saturating_duration_since(last) >= ACCEPT_REPORT_INTERVAL {
                            let count = failure.since_line;
                            let what = if count == 1 { "failure" } else { "failures" };
                            let _ = writeln!(
                                err,
                                "adapter: accept: {name}: {e}; {count} {what} since the last line; accepting again"
                            );
                            failure.last_line = Some(at);
                            failure.since_line = 0;
                        }
                    }
                }
                pause();
            }
        }
    }
}

/// Bind the five sockets of `cfg` and answer each from one instance of
/// the adapter of its own, made by `make` per connection (10.6: a pass
/// is one instance, dropped when the pass ends). The peer check and the
/// place bound of #4346 come before any frame is read.
pub fn bind_and_serve_with(
    cfg: &Config,
    make: impl Fn(&Desk) -> Arc<dyn p::Site> + Send + Sync + 'static,
) -> std::io::Result<Vec<JoinHandle<()>>> {
    // The host's minter, made from its own settings: with no upstream
    // it answers the mint port as the direct path does, and every other
    // frame is byte equal to what this host answered before the port
    // existed (#4421 G2a).
    let mint = Arc::new(CycleMint::new(cfg.upstream.clone(), cfg.repo.clone()));
    bind_and_serve_minting(cfg, make, mint)
}

/// As [`bind_and_serve_with`], with the host's mint made by the caller,
/// so a law can watch the lines it tells.
pub fn bind_and_serve_minting(
    cfg: &Config,
    make: impl Fn(&Desk) -> Arc<dyn p::Site> + Send + Sync + 'static,
    mint: Arc<CycleMint>,
) -> std::io::Result<Vec<JoinHandle<()>>> {
    bind_and_serve_credentialled(cfg, make, mint, None)
}

/// As [`bind_and_serve_minting`], with the host's side of the credential
/// port beside the mint: where it is none, a connection that opens a
/// credential call is refused, as every connection did before the port
/// existed (#5179).
pub fn bind_and_serve_credentialled(
    cfg: &Config,
    make: impl Fn(&Desk) -> Arc<dyn p::Site> + Send + Sync + 'static,
    mint: Arc<CycleMint>,
    cred: Option<Arc<dyn CredentialHost>>,
) -> std::io::Result<Vec<JoinHandle<()>>> {
    let make = Arc::new(make);
    let answers = Arc::new(HostAnswers { mint, cred });
    // One count for the host, not one per socket: the cap of 10.9 is
    // what the host holds at once, whatever socket they came from. The
    // dispatcher's, the console's and MCP's sockets hold a place of it
    // each that no other takes; every socket shares the rest, the
    // cycle's, the agent's and the plugin gate's under a bound of their
    // own beside.
    let counts = Counts::new();
    let mut threads = Vec::new();
    for (socket, listener) in sockets::bind(&cfg.sock_dir)?.into_bound() {
        let want = cfg.peer.clone();
        let group = cfg.group_text.clone();
        let ctx = Accept {
            make: make.clone(),
            answers: answers.clone(),
            counts: counts.of(sockets::Serve::Caller(socket)),
        };
        threads.push(std::thread::spawn(move || {
            let result = accept_loop(
                || listener.accept().map(|(stream, _)| stream),
                |stream| accept(stream, sockets::Serve::Caller(socket), &want, &group, &ctx),
                accept_pause,
            );
            if let Err(e) = result {
                eprintln!("adapter: {} accept: {e}", socket.name());
                std::process::exit(1);
            }
        }));
    }
    // The agent's socket stands where the unit named its uids and nowhere
    // else: its folder is the host's own, its peers are those uids and root
    // alone, and its places are counted against the host beside every
    // other caller's.
    if let Some(agent) = &cfg.agent {
        let listener = sockets::bind_agent(&agent.dir)?;
        let want = match agent.uids[..] {
            [uid] => peer::Peer::Own { uid },
            _ => peer::Peer::Agents {
                uids: agent.uids.clone(),
            },
        };
        let ctx = Accept {
            make: make.clone(),
            answers: answers.clone(),
            counts: counts.of(sockets::Serve::Agent),
        };
        threads.push(std::thread::spawn(move || {
            let result = accept_loop(
                || listener.accept().map(|(stream, _)| stream),
                |stream| accept(stream, sockets::Serve::Agent, &want, "", &ctx),
                accept_pause,
            );
            if let Err(e) = result {
                eprintln!("adapter: {} accept: {e}", sockets::AGENT_NAME);
                std::process::exit(1);
            }
        }));
    }
    Ok(threads)
}

/// What every listener hands each connection it accepts: the maker of
/// the site, the host's answers, and the counts the connection holds a
/// place of ([`Counts::of`] its socket).
struct Accept<F> {
    make: Arc<F>,
    answers: Arc<HostAnswers>,
    counts: Places,
}

/// Bind and serve over the runtime's component: one instance of the
/// adapter per connection, or, where the adapter is held, a site that
/// answers as a host that cannot be reached (10.7).
pub fn bind_and_serve(cfg: &Config, rt: Arc<Runtime>) -> std::io::Result<Vec<JoinHandle<()>>> {
    // The way out is decided once, by the setting that exists: the
    // upstream's client where the settings name an upstream, the direct
    // wire of the runtime's release's own entry where they name none. The
    // wire is made from the very words the table was loaded against
    // (`Runtime::release`), so table and wire can never come apart on two
    // releases. A direct wire the entry cannot give holds the adapter:
    // every call then answers as a host that cannot be reached, and no
    // request leaves on a wire the entry did not build.
    let way: Result<Way, String> = match cfg.upstream.clone() {
        Some(up) => Ok(Way::Upstream(up)),
        None => (|| {
            use tehas_core::plugin::vetted;
            let pin = AdapterPin::parse(&rt.release.0)
                .map_err(|why| format!("the release's adapter pin does not read: {why}"))?;
            let read = vetted::parse_defaults(&rt.release.1)
                .map_err(|why| format!("the release's default entries do not read: {why}"))?;
            let one = vetted::default_adapter(&read, &pin)
                .map_err(|why| format!("the release's adapter entry is held: {why}"))?;
            vetted::default_reach_is_kept(&one.entry).map_err(|why| {
                format!("the default adapter entry of {} is held: {why}", one.plugin)
            })?;
            direct::Direct::from_release(&one.plugin, &pin.commit, &rt.release.1)
        })()
        .map(Way::Direct),
    };
    // The credential desk rides the same way out as the site, and is
    // none where the way itself is held: a held adapter answers no
    // credential call, as it answers no request (#5179).
    let mint = Arc::new(CycleMint::new(cfg.upstream.clone(), cfg.repo.clone()));
    let cred = way.as_ref().ok().map(|way| {
        Arc::new(CredentialDesk::new(
            rt.clone(),
            Some(way.clone()),
            cfg.settings_row,
        )) as Arc<dyn CredentialHost>
    });
    bind_and_serve_credentialled(
        cfg,
        move |desk| {
            let way = match &way {
                Ok(way) => way.clone(),
                Err(why) => {
                    return Arc::new(Unreached {
                        why: format!("the adapter is held: {why}"),
                    }) as Arc<dyn p::Site>
                }
            };
            match instance(&rt, desk, Some(way)) {
                Ok(adapter) => Arc::new(adapter) as Arc<dyn p::Site>,
                Err(why) => Arc::new(Unreached {
                    why: format!("the adapter is held: {why}"),
                }) as Arc<dyn p::Site>,
            }
        },
        mint,
        cred,
    )
}

/// One connection, seen from the listener: refused on sight if its peer
/// is not the account its socket admits (the login user holding the
/// instance's group, or the agent's uids and root alone on the agent's
/// socket), or if it finds no place: its socket's own kept place is
/// taken and the shared places, its socket's own bound or the host's
/// whole are full. Answered on a thread of its own else.
fn accept<F>(
    stream: UnixStream,
    socket: sockets::Serve,
    want: &peer::Peer,
    group: &str,
    ctx: &Accept<F>,
) where
    F: Fn(&Desk) -> Arc<dyn p::Site> + Send + Sync + 'static,
{
    let Accept {
        make,
        answers,
        counts,
    } = ctx;
    if let Err(why) = peer::check(&stream, want, group) {
        eprintln!("adapter: {} closed a connection: {why}", socket.name());
        return;
    }
    let slots = match take(counts) {
        Ok(slots) => slots,
        Err(full) => {
            eprintln!(
                "adapter: the host holds its {} {}; a connection of {} was closed unread",
                full.most,
                full.what,
                socket.name()
            );
            return;
        }
    };
    let make = make.clone();
    let answers = answers.clone();
    std::thread::spawn(move || {
        let _slots = slots;
        let desk = Desk::new(limits().renew);
        let site = make(&desk);
        match socket.caller() {
            Some(caller) => serve::answer_credentials(
                stream,
                caller,
                site.as_ref(),
                &desk,
                Some(answers.mint.as_ref()),
                answers.cred.as_deref(),
            ),
            None => serve::answer_agent(stream, site.as_ref(), &desk),
        }
    });
}

#[cfg(test)]
mod accept_laws;

#[cfg(test)]
pub mod sent_tests;

#[cfg(test)]
mod deadline_tests;

#[cfg(test)]
mod table_tests;

#[cfg(test)]
mod loaded_tests;

#[cfg(test)]
mod naming_tests;

#[cfg(test)]
mod live_calls_lock;

#[cfg(test)]
mod author_tests;

#[cfg(test)]
mod replay_tests;

#[cfg(test)]
mod route_words_laws;

#[cfg(test)]
mod answer_tests;

#[cfg(test)]
mod answer_laws;

#[cfg(test)]
mod plugin_laws_tests;

#[cfg(test)]
mod credential_laws;

#[cfg(test)]
mod pinworld_downloads;

#[cfg(test)]
mod agent_road_laws;

#[cfg(test)]
mod end_laws;

#[cfg(test)]
mod person_laws;

#[cfg(test)]
mod pinworld_laws;

#[cfg(test)]
mod page_laws;

#[cfg(test)]
mod tests {
    use super::*;

    fn outbound() -> wh::Outbound {
        wh::Outbound {
            origin: "up".to_string(),
            method: "GET".to_string(),
            path: "/items/{item}".to_string(),
            args: Vec::new(),
            query: Vec::new(),
            headers: Vec::new(),
            body: None,
        }
    }

    /// A wire that says whether it sends through an upstream, and sends
    /// nothing.
    struct Says(bool);

    impl Wire for Says {
        fn send(&mut self, _: &Outgoing<'_>) -> Result<Incoming, Fault> {
            Err(Fault::Unavailable(Sent::No))
        }
        fn upstream(&self) -> bool {
            self.0
        }
    }

    /// The gate's way out says what its wire says: a way that said less
    /// would send the upstream's requests as direct ones.
    #[test]
    fn the_way_says_upstream_as_its_wire_does() {
        for up in [true, false] {
            assert_eq!(Egress(Box::new(Says(up))).upstream(), up);
            let d = Data::with_wire(
                "p",
                "i",
                Vec::new(),
                None,
                Box::new(Says(up)),
                &[],
                Desk::new(limits().renew),
            )
            .expect("the data starts");
            assert_eq!(d.gate.wire().upstream(), up);
        }
        assert!(!direct::Direct::empty().upstream());
        let d = Data::new(
            "p",
            "i",
            None,
            &[],
            Desk::new(limits().renew),
            Way::Direct(direct::Direct::empty()),
        )
        .expect("the data starts");
        assert!(
            !d.gate.wire().upstream(),
            "the host's own wire sends direct"
        );
    }

    /// A host whose settings name an upstream gives each pass a wire to
    /// it, and one whose settings name none the direct wire of the
    /// entry: neither falls back to the other.
    #[test]
    fn a_host_with_an_upstream_sends_through_it() {
        let fixtures =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/upstream");
        let dir = std::env::temp_dir().join(format!("host-up-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a directory");
        for (id, name) in [
            ("upstream-cert", "client-long.pem"),
            ("upstream-key", "client-long-key.pem"),
        ] {
            std::fs::copy(fixtures.join(name), dir.join(id)).expect("copied");
        }
        let pin = std::fs::read_to_string(fixtures.join("upstream-a.spki")).expect("a pin");
        let (pin, creds) = (pin.trim().to_string(), dir.display().to_string());
        let lookup = move |name: &str| match name {
            "TEHAS_ADAPTER_UPSTREAM" => Some("https://upstream.test".to_string()),
            "TEHAS_ADAPTER_UPSTREAM_SPKI" => Some(pin.clone()),
            "CREDENTIALS_DIRECTORY" => Some(creds.clone()),
            _ => None,
        };
        let up = crate::egress::config::load(&lookup);
        let _ = std::fs::remove_dir_all(&dir);
        let up = up.expect("the upstream loads").expect("an upstream");
        let d = Data::new(
            "p",
            "i",
            None,
            &[],
            Desk::new(limits().renew),
            Way::Upstream(up),
        )
        .expect("the data starts");
        assert!(
            d.gate.wire().upstream(),
            "the pass sends through the upstream"
        );
        let d = Data::new(
            "p",
            "i",
            None,
            &[],
            Desk::new(limits().renew),
            Way::Direct(direct::Direct::empty()),
        )
        .expect("the data starts");
        assert!(
            !d.gate.wire().upstream(),
            "no upstream, the pass gets the direct wire, which dials none of the refused addresses"
        );
    }

    /// A stranger's call begins bare and writes nothing: the shim says
    /// the handle is a stranger's, and the call the table named enters
    /// with no credential and no writes, whatever it named. The mark
    /// rides the handle alone: the next entry of a known handle begins
    /// as its table named.
    #[test]
    fn a_strangers_call_begins_bare_and_writes_nothing() {
        let mut d = Data::new(
            "p",
            "i",
            None,
            &[],
            Desk::new(limits().renew),
            Way::Direct(direct::Direct::empty()),
        )
        .expect("the data starts");
        // The call a table would have begun: the factory's credential,
        // and writes of its own.
        d.call = Call {
            method: "adapter.test".to_string(),
            credential: Credential::Factory,
            routes: Vec::new(),
            writes: 3,
        };
        d.bounded(At::new(now_secs() + 30), None);
        let begun = d.last.clone().expect("a call began");
        assert_eq!(begun.credential, Credential::Factory, "as it was named");
        assert_eq!(begun.writes, 3, "as it was named");
        // The same entry on a stranger's handle.
        d.stranger(true);
        d.bounded(At::new(now_secs() + 30), None);
        let begun = d.last.clone().expect("a call began");
        assert_eq!(
            begun.credential,
            Credential::None,
            "a stranger's call carries no credential"
        );
        assert_eq!(begun.writes, 0, "a stranger's call writes nothing");
        // The mark does not outlive the stranger's entry.
        d.stranger(false);
        d.bounded(At::new(now_secs() + 30), None);
        let begun = d.last.expect("a call began");
        assert_eq!(
            begun.credential,
            Credential::Factory,
            "a known handle's call begins as its table named"
        );
        assert_eq!(begun.writes, 3);
    }

    /// A read route of the person laws: one origin, no variable, and the
    /// instance's word nowhere needed.
    fn plain_route(path: &str) -> tehas_adapter_api::http::grant::Route {
        tehas_adapter_api::http::grant::Route {
            origin: "up".to_string(),
            method: "GET".to_string(),
            path: path.to_string(),
            vars: Vec::new(),
            query: Vec::new(),
            body: None,
            write: false,
            idempotent: true,
            persisted: None,
        }
    }

    /// A person's token of the laws: no shape of a live one, with its
    /// end an hour off.
    fn law_person_token() -> p::Token {
        p::Token::new(
            p::Secret::new("law-person-token"),
            At::new(now_secs() + 3600),
        )
    }

    /// The person's law at the entry: a call begun under a person's
    /// credential runs under it, and the gate is handed their token.
    #[test]
    fn a_person_call_begins_under_their_credential_alone() {
        let mut d = Data::new(
            "p",
            "i",
            None,
            &[],
            Desk::new(limits().renew),
            Way::Direct(direct::Direct::empty()),
        )
        .expect("the data starts");
        d.call = Call {
            method: "tickets.what-is".to_string(),
            credential: Credential::Person,
            routes: vec![plain_route("/items")],
            writes: 0,
        };
        d.test_person = Some(law_person_token());
        d.bounded(At::new(now_secs() + 30), None);
        let begun = d.last.clone().expect("a call began");
        assert_eq!(
            begun.credential,
            Credential::Person,
            "the call runs under the person's own credential"
        );
        assert!(d.lent_person.is_some(), "the gate got their token");
    }

    /// A route that takes an account's name from the adapter, not from
    /// the instance's own word, is no route of a person's call: the call
    /// is sent nothing.
    #[test]
    fn an_unrooted_route_is_cleared_under_a_person() {
        let mut d = Data::new(
            "p",
            "i",
            None,
            &[],
            Desk::new(limits().renew),
            Way::Direct(direct::Direct::empty()),
        )
        .expect("the data starts");
        let mut route = plain_route("/items/{login}");
        route.vars = vec![(
            "login".to_string(),
            tehas_adapter_api::http::grant::Var::Adapter(
                tehas_adapter_api::http::grant::Type::Login,
            ),
        )];
        d.call = Call {
            method: "tickets.what-is".to_string(),
            credential: Credential::Person,
            routes: vec![route],
            writes: 0,
        };
        d.test_person = Some(law_person_token());
        d.bounded(At::new(now_secs() + 30), None);
        let begun = d.last.clone().expect("a call began");
        assert!(
            begun.routes.is_empty() && begun.writes == 0,
            "a route naming an account from the adapter is no route of a person's call"
        );
        // The call is no method a person is served, so the refusal is the
        // component's to word, as before.
        assert!(!d.desk.person_refused());
        assert!(d.lent_person.is_none(), "nothing of the call was sent");
    }

    /// A person's call reads no document and no search: a route of a
    /// persisted operation, and a route whose path names the reach's
    /// search field, are both cleared, while a rooted route of the same
    /// reach stands.
    #[test]
    fn a_person_reads_no_document_and_no_search() {
        let search = tehas_ports::Search {
            scope: "repo".to_string(),
            plain: Vec::new(),
            dated: Vec::new(),
            refused: Vec::new(),
            field: Some("search".to_string()),
            argument: Some("query".to_string()),
            key: Some("q".to_string()),
            order: None,
        };
        let reach = tehas_ports::Reach {
            roots: vec![tehas_ports::Root {
                origin: "up".to_string(),
                path: "/workspaces/{owner}/{name}".to_string(),
                barred: vec![],
            }],
            locators: Vec::new(),
            exact: Vec::new(),
            chosen: Vec::new(),
            persisted: None,
            search: Some(search.clone()),
            authored: None,
            answers: None,
            headers: Default::default(),
        };
        let table = Arc::new(Table {
            origins: Vec::new(),
            repository: None,
            reach: Some(reach),
            uses_instance: false,
            methods: BTreeMap::new(),
            carrier: None,
        });
        let text = "query One { viewer { login } }";
        use sha2::Digest as _;
        let sum: String = sha2::Sha256::digest(text)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let operation = tehas_adapter_api::http::grant::Operation::new(
            "One",
            tehas_adapter_api::http::grant::Kind::Query,
            &sum,
            text,
            &search,
        )
        .expect("the operation is its own");
        let mut d = Data::new(
            "p",
            "i",
            Some(table),
            &[],
            Desk::new(limits().renew),
            Way::Direct(direct::Direct::empty()),
        )
        .expect("the data starts");
        // The document's route, as only a persisted route may be.
        let mut document = plain_route("/gql");
        document.vars = vec![(
            "repo".to_string(),
            tehas_adapter_api::http::grant::Var::Instance("repo".to_string()),
        )];
        document.body = Some(1024);
        document.persisted = Some(operation);
        // The search's route: a path segment naming the reach's field.
        let searching = plain_route("/items/search");
        d.test_person = Some(law_person_token());
        for (name, route) in [("document", document), ("search", searching)] {
            d.call = Call {
                method: "tickets.what-is".to_string(),
                credential: Credential::Person,
                routes: vec![route],
                writes: 0,
            };
            d.bounded(At::new(now_secs() + 30), None);
            let begun = d.last.clone().expect("a call began");
            assert!(
                begun.routes.is_empty(),
                "the {name} route is no route of a person's call"
            );
        }
        // A rooted route of the same reach stands.
        d.call = Call {
            method: "tickets.what-is".to_string(),
            credential: Credential::Person,
            routes: vec![plain_route("/items")],
            writes: 0,
        };
        d.bounded(At::new(now_secs() + 30), None);
        let begun = d.last.expect("a call began");
        assert_eq!(begun.routes.len(), 1, "the rooted route stands");
    }

    /// A table call that asks a person's credential while the frame
    /// carried none begins nothing: the gate sends no request of it.
    #[test]
    fn a_person_entry_with_nothing_carried_begins_nothing() {
        let script = vec![Ok(Incoming {
            status: 200,
            headers: Vec::new(),
            body: Vec::new(),
            peer: None,
        })];
        let granted = Origin::new("up", "https://up.example", true, &["GET"], Body::None)
            .expect("the origin is exact");
        let mut d = Data::with_wire(
            "p",
            "i",
            vec![granted],
            None,
            Box::new(Scripted(script.into())),
            &[],
            Desk::new(limits().renew),
        )
        .expect("the data starts");
        d.call = Call {
            method: "tickets.what-is".to_string(),
            credential: Credential::Person,
            routes: vec![plain_route("/items")],
            writes: 0,
        };
        d.bounded(At::new(now_secs() + 30), None);
        assert!(d.lent_person.is_none(), "no token was carried");
        let asked = wh::Outbound {
            origin: "up".to_string(),
            method: "GET".to_string(),
            path: "/items".to_string(),
            args: Vec::new(),
            query: Vec::new(),
            headers: Vec::new(),
            body: None,
        };
        let got = wh::Host::request(&mut d.gate, asked);
        assert!(got.is_err(), "a call that never began sends nothing");
    }

    /// The person laws' table: the entry's one root of the instance's
    /// repository and one planned write method, its route as the law
    /// names it.
    fn person_law_data(route: tehas_adapter_api::http::grant::Route) -> Data {
        person_law_data_of("tickets.file", route)
    }

    /// [`person_law_data`], the route's method named `method`.
    fn person_law_data_of(method: &str, route: tehas_adapter_api::http::grant::Route) -> Data {
        let reach = tehas_ports::Reach {
            roots: vec![tehas_ports::Root {
                origin: "up".to_string(),
                path: "/repos/{owner}/{repo}".to_string(),
                barred: vec!["repos".to_string(), "networks".to_string()],
            }],
            locators: Vec::new(),
            exact: Vec::new(),
            chosen: Vec::new(),
            persisted: None,
            search: None,
            authored: None,
            answers: None,
            headers: Default::default(),
        };
        let fills = vec![Fill::Loaded; route.vars.len()];
        let mut methods = BTreeMap::new();
        methods.insert(
            method.to_string(),
            Routed {
                credential: Credential::Factory,
                writes: 1,
                routes: vec![Planned {
                    operation: String::new(),
                    route,
                    fills,
                    sink: None,
                }],
            },
        );
        let table = Arc::new(Table {
            origins: Vec::new(),
            repository: None,
            reach: Some(reach),
            uses_instance: false,
            methods,
            carrier: None,
        });
        Data::new(
            "p",
            "tehas-app/tehas-factory",
            Some(table),
            &[],
            Desk::new(limits().renew),
            Way::Direct(direct::Direct::empty()),
        )
        .expect("the data starts")
    }

    /// The allow test holds by itself: a `name` from the wire standing
    /// at the root's own place is no label, and the method goes whole
    /// nowhere, planning no route.
    #[test]
    fn a_name_from_the_wire_at_the_roots_place_refuses_the_whole_method() {
        let mut route = plain_route("/repos/{owner}/{name}/issues");
        route.method = "POST".to_string();
        route.write = true;
        route.idempotent = false;
        route.body = Some(1024);
        route.vars = vec![
            (
                "owner".to_string(),
                tehas_adapter_api::http::grant::Var::Instance("tehas-app".to_string()),
            ),
            (
                "name".to_string(),
                tehas_adapter_api::http::grant::Var::Adapter(
                    tehas_adapter_api::http::grant::Type::Text(100),
                ),
            ),
        ];
        let none = |_name: &str| None;
        let call = person_law_data(route).person_call("tickets.file", &none);
        let call = call.expect("the plan is made and refused");
        assert!(
            call.routes.is_empty() && call.writes == 0,
            "a name from the wire at the root's place is no label"
        );
    }

    /// A route that fills the root's braces with words of another
    /// repository refuses the whole method: the rule of the instance's
    /// word holds by itself, not only at the gate's filled path.
    #[test]
    fn a_literal_of_another_repository_refuses_the_whole_method() {
        let mut route = plain_route("/repos/other/place/issues");
        route.method = "POST".to_string();
        route.write = true;
        route.idempotent = false;
        route.body = Some(1024);
        let none = |_name: &str| None;
        let call = person_law_data(route).person_call("tickets.file", &none);
        let call = call.expect("the plan is made and refused");
        assert!(
            call.routes.is_empty() && call.writes == 0,
            "words of another repository at the root's places open nothing"
        );
    }

    /// The route that files an issue, its owner filled by `owner` and its
    /// repository by the instance's word.
    fn filing_route(
        owner: tehas_adapter_api::http::grant::Var,
    ) -> tehas_adapter_api::http::grant::Route {
        let mut route = plain_route("/repos/{owner}/{repo}/issues");
        route.method = "POST".to_string();
        route.write = true;
        route.idempotent = false;
        route.body = Some(1024);
        let repo = tehas_adapter_api::http::grant::Var::Instance("tehas-factory".to_string());
        route.vars = vec![("owner".to_string(), owner), ("repo".to_string(), repo)];
        route
    }

    /// An `owner` from the wire refuses the whole method, wherever else
    /// the route stands with the instance.
    #[test]
    fn an_owner_from_the_wire_refuses_the_whole_method() {
        use tehas_adapter_api::http::grant::{Type, Var};
        let route = filing_route(Var::Adapter(Type::Login));
        let none = |_name: &str| None;
        let call = person_law_data(route).person_call("tickets.file", &none);
        let call = call.expect("the plan is made and refused");
        assert!(
            call.routes.is_empty() && call.writes == 0,
            "an owner from the wire is no word of the instance"
        );
    }

    /// A served method the plan refuses whole begins with no route, no
    /// write and nothing sent, as it did, and the desk is told so; one the
    /// plan lets go is not told of.
    #[test]
    fn a_served_call_the_plan_refuses_is_told_to_the_desk() {
        let none = |_name: &str| None;
        use tehas_adapter_api::http::grant::{Type, Var};
        for refused in [true, false] {
            // An owner from the wire is no word of the instance.
            let owner = if refused {
                Var::Adapter(Type::Login)
            } else {
                Var::Instance("tehas-app".to_string())
            };
            // A method of the list a person is served, by the table's word.
            let mut d = person_law_data_of("ticket-writes.mark", filing_route(owner));
            d.test_person = Some(law_person_token());
            d.enter(
                Some(("ticket-writes.mark", &none)),
                At::new(now_secs() + 30),
            );
            let begun = d.last.clone().expect("a call began");
            assert_eq!(begun.routes.is_empty(), refused);
            assert_eq!(begun.writes == 0, refused);
            assert_eq!(d.desk.person_refused(), refused);
        }
    }

    /// The runs go under the person by a REST route of the instance; a plan
    /// of a stored document is refused whole and the desk is told so.
    #[test]
    fn the_runs_go_under_the_person_by_rest_and_never_by_a_document() {
        use sha2::Digest as _;
        use tehas_adapter_api::http::grant::{Kind, Operation, Var};
        let search = tehas_ports::Search {
            scope: "repo".to_string(),
            plain: Vec::new(),
            dated: Vec::new(),
            refused: Vec::new(),
            field: Some("search".to_string()),
            argument: Some("query".to_string()),
            key: None,
            order: None,
        };
        let text = "query Runs { viewer { login } }";
        let sum: String = sha2::Sha256::digest(text)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let none = |_name: &str| None;
        for method in ["runs.recent", "runs.run"] {
            for document in [false, true] {
                // Whose words fill the path is all the rule reads of it.
                let mut route = filing_route(Var::Instance("tehas-app".to_string()));
                route.method = "GET".to_string();
                route.write = false;
                route.idempotent = true;
                route.body = None;
                if document {
                    let stored = Operation::new("Runs", Kind::Query, &sum, text, &search);
                    route.persisted = Some(stored.expect("the operation is its own"));
                }
                let mut d = person_law_data_of(method, route);
                d.test_person = Some(law_person_token());
                d.enter(Some((method, &none)), At::new(now_secs() + 30));
                let begun = d.last.clone().expect("a call began");
                assert_eq!(begun.credential, Credential::Person, "{method}");
                assert_eq!(begun.routes.is_empty(), document, "{method}");
                assert_eq!(d.desk.person_refused(), document, "{method}");
            }
        }
    }

    /// The label route of the writers goes whole under the person: a
    /// `name` past the root's length, its braces elsewhere held by the
    /// instance, is the label's own and rides.
    #[test]
    fn the_label_route_of_the_writers_goes_whole_under_the_person() {
        let mut route = plain_route("/repos/{owner}/{repo}/labels/{name}");
        route.method = "PATCH".to_string();
        route.write = true;
        route.idempotent = false;
        route.body = Some(1024);
        route.vars = vec![
            (
                "owner".to_string(),
                tehas_adapter_api::http::grant::Var::Instance("tehas-app".to_string()),
            ),
            (
                "repo".to_string(),
                tehas_adapter_api::http::grant::Var::Instance("tehas-factory".to_string()),
            ),
            (
                "name".to_string(),
                tehas_adapter_api::http::grant::Var::Adapter(
                    tehas_adapter_api::http::grant::Type::Label,
                ),
            ),
        ];
        let none = |_name: &str| None;
        let call = person_law_data(route).person_call("tickets.file", &none);
        let call = call.expect("the plan is made");
        assert_eq!(
            call.routes.len(),
            1,
            "a name past the root's length is the label's and rides"
        );
    }

    /// The rooted person call reaches the wire under their token: the
    /// same request that the unbegun call could not make.
    #[test]
    fn a_rooted_person_call_sends_under_their_token() {
        let script = vec![Ok(Incoming {
            status: 200,
            headers: Vec::new(),
            body: Vec::new(),
            peer: None,
        })];
        let granted = Origin::new("up", "https://up.example", true, &["GET"], Body::None)
            .expect("the origin is exact");
        let mut d = Data::with_wire(
            "p",
            "i",
            vec![granted],
            None,
            Box::new(Scripted(script.into())),
            &[],
            Desk::new(limits().renew),
        )
        .expect("the data starts");
        d.call = Call {
            method: "tickets.what-is".to_string(),
            credential: Credential::Person,
            routes: vec![plain_route("/items")],
            writes: 0,
        };
        d.test_person = Some(law_person_token());
        d.bounded(At::new(now_secs() + 30), None);
        let asked = wh::Outbound {
            origin: "up".to_string(),
            method: "GET".to_string(),
            path: "/items".to_string(),
            args: Vec::new(),
            query: Vec::new(),
            headers: Vec::new(),
            body: None,
        };
        let got = wh::Host::request(&mut d.gate, asked);
        assert!(got.is_ok(), "the rooted call is made: {got:?}");
    }

    /// A wire that answers as its script says, and sends nothing.
    struct Scripted(std::collections::VecDeque<Result<Incoming, Fault>>);

    impl Wire for Scripted {
        fn send(&mut self, _: &Outgoing<'_>) -> Result<Incoming, Fault> {
            self.0
                .pop_front()
                .unwrap_or(Err(Fault::Unavailable(Sent::No)))
        }
        fn upstream(&self) -> bool {
            false
        }
    }

    /// 10.7: the operator is told the upstream path's cause once per
    /// change, as `call origin: cause` in the host's own words: never a
    /// query, a value or a word the upstream wrote.
    #[test]
    fn the_host_tells_an_upstream_cause_once_per_change() {
        /// A success, which the upstream's word makes no success.
        const FINE: u16 = 200;
        let down = || Err(Fault::Upstream(Sent::No, Cause::Down));
        let worded = Ok(Incoming {
            status: FINE,
            headers: vec![("tehas-upstream-error".to_string(), "zzz-word".to_string())],
            body: Vec::new(),
            peer: None,
        });
        let script = vec![
            down(),
            down(),
            Err(Fault::Upstream(Sent::No, Cause::KeyMismatch)),
            down(),
            worded,
        ];
        let granted = Origin::new("up", "https://up.example", false, &["GET"], Body::None)
            .expect("the origin is exact");
        let mut d = Data::with_wire(
            "p",
            "i",
            vec![granted],
            None,
            Box::new(Scripted(script.into())),
            &[],
            Desk::new(limits().renew),
        )
        .expect("the data starts");
        d.call = Call {
            method: "tickets.list".to_string(),
            credential: Credential::None,
            routes: vec![tehas_adapter_api::http::grant::Route {
                origin: "up".to_string(),
                method: "GET".to_string(),
                path: "/items".to_string(),
                vars: Vec::new(),
                query: vec![("q".to_string(), tehas_adapter_api::http::grant::Type::Ref)],
                body: None,
                write: false,
                idempotent: true,
                persisted: None,
            }],
            writes: 0,
        };
        d.bounded(At::new(now_secs() + 30), None);
        let asked = || wh::Outbound {
            origin: "up".to_string(),
            method: "GET".to_string(),
            path: "/items".to_string(),
            args: Vec::new(),
            query: vec![("q".to_string(), "secret".to_string())],
            headers: Vec::new(),
            body: None,
        };
        let mut lines = Vec::new();
        for _ in 0..4 {
            let before = d.gate.records().len();
            let _ = wh::Host::request(&mut d.gate, asked());
            lines.extend(d.told(before));
        }
        assert_eq!(
            lines,
            [
                "tickets.list up: upstream down",
                "tickets.list up: upstream key mismatch",
                "tickets.list up: upstream down",
            ]
        );
        let before = d.gate.records().len();
        let _ = wh::Host::request(&mut d.gate, asked());
        lines.extend(d.told(before));
        // A fault carries no text of the upstream's: an answer that bore
        // its word reaches no line but through a cause of the host's own.
        assert_eq!(lines.len(), 3, "{lines:?}");
        for line in &lines {
            assert!(!line.contains("secret"), "{line}");
            assert!(!line.contains("zzz-word"), "{line}");
        }
    }

    /// 10.4: a token is renewed while it has fewer than ten minutes left,
    /// and a token past the renewal window outlasts any one request.
    #[test]
    fn renewal_begins_with_fewer_than_ten_minutes_left() {
        let l = limits();
        assert!(l.renew < Duration::from_secs(600), "{:?}", l.renew);
        assert!(l.renew > l.request + l.margin);
    }

    /// The host's caps and the gate's defaults renew a token at the same
    /// time left, so a gate made with either renews as 10.4 says.
    #[test]
    fn the_hosts_renewal_time_is_the_gates_default() {
        assert_eq!(limits().renew, Limits::default().renew);
        assert_eq!(Limits::default().renew, Duration::from_secs(540));
    }

    /// The margin law of 10.9, told without a clock race: a call with no
    /// more time left than a request needs asks its request nowhere, and
    /// one with time to spare puts it to the gate, which answers it on
    /// its own rules.
    #[test]
    fn a_request_without_time_left_inside_the_call_is_answered_unsent() {
        let mut d = Data::new(
            "p",
            "i",
            None,
            &[],
            Desk::new(limits().renew),
            Way::Direct(direct::Direct::empty()),
        )
        .expect("the data starts");
        // One second to its end: the margin each hop keeps, so a call
        // this short of its deadline sends nothing. The count is written
        // here, not from the constant, so the law moves when the margin
        // does.
        d.bounded(At::new(now_secs() + 1), None);
        assert!(
            matches!(
                wh::Host::request(&mut d, outbound()),
                Err(wh::Error::Timeout(w::Sent::No))
            ),
            "a request with no more time than its own margin does not leave"
        );
        d.bounded(At::new(now_secs() + 3), None);
        assert!(
            matches!(
                wh::Host::request(&mut d, outbound()),
                Err(wh::Error::Refused(_))
            ),
            "a request with time asks the gate, which refuses it off its routes"
        );
    }

    /// The summed count takes a failed growth back once, only the growth
    /// the question just before it let through, and never one an earlier
    /// call made.
    #[test]
    fn a_failed_growth_takes_back_its_own_bytes_alone() {
        let mut d = Data::new(
            "p",
            "i",
            None,
            &[],
            Desk::new(limits().renew),
            Way::Direct(direct::Direct::empty()),
        )
        .expect("the data starts");
        let page = 64 << 10;
        assert!(d.memory_growing(0, 10 * page, None).expect("asked"));
        assert_eq!(d.mem_bytes, 10 * page);
        assert!(d.memory_growing(10 * page, 12 * page, None).expect("asked"));
        d.memory_grow_failed(wasmtime::Error::msg("no room"))
            .expect("told");
        assert_eq!(d.mem_bytes, 10 * page, "the failed growth went back");
        d.memory_grow_failed(wasmtime::Error::msg("no room"))
            .expect("told");
        assert_eq!(d.mem_bytes, 10 * page, "and only once");
        assert!(d.memory_growing(10 * page, 11 * page, None).expect("asked"));
        d.bounded(At::new(now_secs() + 30), None);
        d.memory_grow_failed(wasmtime::Error::msg("no room"))
            .expect("told");
        assert_eq!(
            d.mem_bytes,
            11 * page,
            "a growth of an earlier call stays counted"
        );
    }

    /// The count the shim reads is the gate's own truth: a request the
    /// gate refused asked nothing of the wire, and the count begins
    /// clean as each call enters.
    #[test]
    fn the_count_of_requests_is_the_calls_own() {
        let mut d = Data::new(
            "p",
            "i",
            None,
            &[],
            Desk::new(limits().renew),
            Way::Direct(direct::Direct::empty()),
        )
        .expect("the data starts");
        d.bounded(At::new(now_secs() + 30), None);
        assert!(wh::Host::request(&mut d, outbound()).is_err());
        assert!(!d.made_request(), "the gate refused; the host sent nothing");
        d.asked = true;
        d.bounded(At::new(now_secs() + 30), None);
        assert!(!d.made_request(), "the entry count begins clean");
    }

    // The credential rows read back into the ends' items (#5179): the
    // reader takes the words the reach row recorded, by the names the
    // credential contract gives. The taken below is no fixture of its
    // own: a row takes it from an answer, as the hop of a call does.

    /// The taken of one laws' row: `take` names, per word, the members
    /// of `answer` it walks to. `perms` is the list the render sent.
    fn cred_taken(answer: &str, take: &[(&str, &[&str])]) -> edge::Taken {
        let row = p::Exact {
            origin: "api".to_string(),
            method: "POST".to_string(),
            path: "/x".to_string(),
            vars: std::collections::BTreeMap::new(),
            keys: std::collections::BTreeMap::new(),
            body: None,
            credential: p::Class::Taken,
            search: None,
            methods: vec!["credentials.app".to_string()],
            at: None,
            answer: Some(p::reach::Answer {
                take: take
                    .iter()
                    .map(|(w, path)| {
                        (
                            w.to_string(),
                            path.iter()
                                .map(|m| p::reach::Member::Word(m.to_string()))
                                .collect(),
                        )
                    })
                    .collect(),
                equal: Default::default(),
                standings: Default::default(),
                show: None,
            }),
            app: Some(p::AppSpec {
                assertion: "jwt-rs256".to_string(),
                levels: vec!["read".to_string(), "write".to_string()],
                beside: std::collections::BTreeMap::new(),
            }),
            grants: Some(
                [(
                    "files".to_string(),
                    [("metadata".to_string(), "read".to_string())]
                        .into_iter()
                        .collect(),
                )]
                .into_iter()
                .collect(),
            ),
            needs: None,
            pages: None,
            form: None,
        };
        let reach = p::Reach {
            roots: Vec::new(),
            locators: Vec::new(),
            exact: vec![row.clone()],
            chosen: Vec::new(),
            persisted: None,
            search: None,
            authored: None,
            answers: None,
            headers: Default::default(),
        };
        let values = edge::Values {
            project: "acme/widgets".to_string(),
            scope: None,
            code: None,
            back: None,
            name: None,
            client: None,
        };
        let rendered = edge::Rendered {
            path: String::new(),
            body: None,
            perms: Vec::new(),
        };
        let mut taken = edge::Taken::default();
        row.take(
            &reach,
            &values,
            &mut taken,
            now_secs(),
            &edge::Proof::of(&rendered, 200, answer.as_bytes()),
        )
        .expect("the answer proves whole");
        taken
    }

    /// The calendar text one hour on, the form a row proves an end in.
    fn an_hour_on() -> (i64, String) {
        let secs = now_secs() + 3600;
        (
            secs,
            tehas_ports::events::rfc3339::text(At::new(secs)).expect("the calendar text"),
        )
    }

    /// The component's own answer of the App's facts, as the export lifts it.
    fn app_answer(grants: &[(&str, &str)], on: &[&str], here: bool) -> shim::CredentialAnswer {
        shim::CredentialAnswer::App {
            grants: grants
                .iter()
                .map(|(n, l)| (n.to_string(), l.to_string()))
                .collect(),
            on: on.iter().map(|n| n.to_string()).collect(),
            here,
        }
    }

    #[test]
    fn the_app_facts_come_from_the_component_and_its_account_from_the_row() {
        let taken = cred_taken(
            r#"{"kind":"bot","account-login":"tehas-bot","account-id":7}"#,
            &[
                ("kind", &["kind"]),
                ("account-login", &["account-login"]),
                ("account-id", &["account-id"]),
            ],
        );
        let got = credential_item(
            Method::App,
            Some(Ok(app_answer(
                &[("metadata", "read")],
                &["tehas-owner"],
                true,
            ))),
            Some(&taken),
            "acme/widgets",
            None,
        )
        .expect("the app reads");
        let facts = cred::of_app(&got).expect("the caller reads the facts back");
        assert_eq!(facts.account.login.as_str(), "tehas-bot");
        assert_eq!(
            facts.account.id.as_ref().map(|i| i.as_str()),
            Some("7"),
            "the id a row proves is a number, and the ports' id is its text"
        );
        assert!(facts.here, "the component's here is the end's here");
        assert_eq!(
            facts
                .on
                .iter()
                .map(|l| l.as_str().to_string())
                .collect::<Vec<_>>(),
            vec!["tehas-owner".to_string()],
            "the installed list the component answers is the end's list"
        );
        assert_eq!(
            facts.grants,
            vec![("metadata".to_string(), "read".to_string())],
            "the grants the component answers are the end's grants"
        );
    }

    #[test]
    fn a_group_is_the_component_s_answer_and_nothing_else() {
        // The host proves nothing of its own at this end: it passes the
        // export's answer on, and the faults of the export are the
        // call's faults (tehas-app/tehas-factory#5533).
        assert_eq!(
            credential_item(
                Method::IsGroup,
                Some(Ok(shim::CredentialAnswer::Group(true))),
                None,
                "acme/widgets",
                None
            )
            .expect("the group reads"),
            Item::Bool(true)
        );
        assert_eq!(
            credential_item(
                Method::IsGroup,
                Some(Ok(shim::CredentialAnswer::Group(false))),
                None,
                "acme/widgets",
                None
            )
            .expect("the person reads"),
            Item::Bool(false)
        );
        assert_eq!(
            credential_item(
                Method::IsGroup,
                Some(Err(p::Outcome::NotFound)),
                None,
                "acme/widgets",
                None
            ),
            Err(p::Outcome::NotFound),
            "not there passes on as not there, as the site knows no such account"
        );
        assert_eq!(
            credential_item(
                Method::IsGroup,
                Some(Ok(shim::CredentialAnswer::Unit)),
                None,
                "acme/widgets",
                None
            ),
            Err(p::Outcome::Unread(p::Unread::Inconsistent)),
            "an answer with no group in it is one the host cannot read"
        );
        assert_eq!(
            credential_item(Method::IsGroup, None, None, "acme/widgets", None),
            Err(p::Outcome::Unread(p::Unread::Inconsistent)),
            "an export that trapped leaves the host no answer to pass on"
        );
    }

    #[test]
    fn the_mint_carries_the_token_its_end_and_the_project_whole() {
        let (secs, cal) = an_hour_on();
        let taken = cred_taken(
            &format!(r#"{{"access_token":"m1nt-tok3n","expires_at":"{cal}","id":7}}"#),
            &[
                ("token", &["access_token"]),
                ("until", &["expires_at"]),
                ("project-id", &["id"]),
            ],
        );
        let got = credential_item(
            Method::Mint,
            Some(Ok(shim::CredentialAnswer::Unit)),
            Some(&taken),
            "acme/widgets",
            Some(p::Scope::Files),
        )
        .expect("the mint reads");
        let minted = cred::of_mint(&got).expect("the caller reads the mint back");
        assert_eq!(minted.token.secret.expose(), "m1nt-tok3n");
        assert_eq!(
            minted.token.until.secs(),
            secs,
            "the end the row proved as calendar text reads back as the instant it names"
        );
        assert_eq!(minted.project.as_str(), "acme/widgets");
        assert_eq!(
            minted.id.as_str(),
            "7",
            "the project id is the row's number as text"
        );
        assert_eq!(minted.scope, p::Scope::Files);
    }

    #[test]
    fn the_signed_in_person_comes_with_their_token() {
        let (secs, cal) = an_hour_on();
        let taken = cred_taken(
            &format!(
                r#"{{"access_token":"p3rson-tok3n","expires_at":"{cal}","login":"tehas-person","id":77}}"#
            ),
            &[
                ("token", &["access_token"]),
                ("until", &["expires_at"]),
                ("login", &["login"]),
                ("account-id", &["id"]),
            ],
        );
        let got = credential_item(
            Method::SignedIn,
            Some(Ok(shim::CredentialAnswer::Unit)),
            Some(&taken),
            "acme/widgets",
            None,
        )
        .expect("the sign-in reads");
        let signed = cred::of_signed_in(&got).expect("the caller reads the person back");
        assert_eq!(signed.account.login.as_str(), "tehas-person");
        assert_eq!(signed.account.id.as_ref().map(|i| i.as_str()), Some("77"));
        assert_eq!(signed.token.secret.expose(), "p3rson-tok3n");
        assert_eq!(signed.token.until.secs(), secs);
    }

    #[test]
    fn the_made_app_comes_with_its_key_and_its_client() {
        let taken = cred_taken(
            r#"{"app":"My App","login":"tehas-bot","key":"-----BEGIN PRIVATE KEY-----\nbmdfc3R1ZmY=\n-----END PRIVATE KEY-----\n","client-id":"Iv1.abc123","client-secret":"s3cr3t-v4lu3"}"#,
            &[
                ("app", &["app"]),
                ("login", &["login"]),
                ("key", &["key"]),
                ("client-id", &["client-id"]),
                ("client-secret", &["client-secret"]),
            ],
        );
        let got = credential_item(
            Method::AppMade,
            Some(Ok(shim::CredentialAnswer::Unit)),
            Some(&taken),
            "acme/widgets",
            None,
        )
        .expect("the made app reads");
        let made = cred::of_app_made(&got).expect("the caller reads the app back");
        assert_eq!(made.app, "My App");
        assert_eq!(made.login.as_str(), "tehas-bot");
        assert!(made.key.expose().starts_with("-----BEGIN PRIVATE KEY-----"));
        let client = made.client.expect("the row named a client");
        assert_eq!(client.id, "Iv1.abc123");
        assert_eq!(client.secret.expose(), "s3cr3t-v4lu3");
    }

    /// The direct path's conversion (tehas-app/tehas-factory#5240): the
    /// component reads the status of the conversion itself, and its word
    /// ends the call. A site that does not know the code ends with the
    /// site's word, and the row that stayed empty never turns it into
    /// the hosts unread.
    #[test]
    fn a_refused_conversion_ends_with_the_components_word_not_the_hosts_unread() {
        for why in [
            p::Outcome::NotFound,
            p::Outcome::Forbidden,
            p::Outcome::SignedOut,
        ] {
            assert_eq!(
                credential_item(
                    Method::AppMade,
                    Some(Err(why.clone())),
                    None,
                    "acme/widgets",
                    None
                ),
                Err(why),
                "the component's own word ends the made-app call"
            );
        }
    }

    #[test]
    fn a_row_with_no_take_is_an_answer_the_host_cannot_read() {
        for (method, scope, answer) in [
            (Method::App, None, Some(Ok(app_answer(&[], &[], true)))),
            (Method::Mint, Some(p::Scope::Files), None),
            (Method::SignedIn, None, None),
            (Method::AppMade, None, None),
        ] {
            let answer = match answer {
                Some(a) => Some(a),
                None => Some(Ok(shim::CredentialAnswer::Unit)),
            };
            assert_eq!(
                credential_item(method, answer, None, "acme/widgets", scope),
                Err(p::Outcome::Unread(p::Unread::Inconsistent)),
                "a call whose row took nothing is read as unread, never as empty: {:?}",
                method.word()
            );
        }
        // Where the site does not know the install the component says
        // so with its here of none, and the call ends installed
        // nowhere: not a fault (tehas-app/tehas-factory#5533).
        // The account still carries its id: a login alone is unread there
        // too.
        let login_alone = cred_taken(
            r#"{"account-login":"tehas-bot"}"#,
            &[("account-login", &["account-login"])],
        );
        assert_eq!(
            credential_item(
                Method::App,
                Some(Ok(app_answer(&[], &[], false))),
                Some(&login_alone),
                "acme/widgets",
                None
            ),
            Err(p::Outcome::Unread(p::Unread::Inconsistent)),
            "an account without its id is no account, installed nowhere or not"
        );
        let account = cred_taken(
            r#"{"account-login":"tehas-bot","account-id":7}"#,
            &[
                ("account-login", &["account-login"]),
                ("account-id", &["account-id"]),
            ],
        );
        let got = credential_item(
            Method::App,
            Some(Ok(app_answer(&[], &[], false))),
            Some(&account),
            "acme/widgets",
            None,
        )
        .expect("the nowhere install reads");
        let facts = cred::of_app(&got).expect("the caller reads the facts back");
        assert!(!facts.here, "the App stands installed nowhere");
        let (_, cal) = an_hour_on();
        let no_id = cred_taken(
            &format!(r#"{{"access_token":"m1nt-tok3n","expires_at":"{cal}"}}"#),
            &[("token", &["access_token"]), ("until", &["expires_at"])],
        );
        assert_eq!(
            credential_item(
                Method::Mint,
                Some(Ok(shim::CredentialAnswer::Unit)),
                Some(&no_id),
                "acme/widgets",
                Some(p::Scope::Files)
            ),
            Err(p::Outcome::Unread(p::Unread::Inconsistent)),
            "a mint with no project id is no mint"
        );
        assert_eq!(
            credential_item(
                Method::Mint,
                Some(Ok(shim::CredentialAnswer::Unit)),
                Some(&no_id),
                "acme/widgets",
                None
            ),
            Err(p::Outcome::Unread(p::Unread::Inconsistent)),
            "a mint that asked no scope is no mint"
        );
    }

    /// The kinds of the host's own App answer stand apart at the end,
    /// one row each: the not-yet word refuses the industry by name and
    /// never reads as a site that is down (tehas-app/tehas-industry#3100).
    #[test]
    fn the_app_answer_ends_stand_apart_one_row_each() {
        let facts = p::read_app(p::APP_ANSWER.as_bytes(), "acme/web").expect("the sample reads");
        let mut facts = facts;
        facts.knows = Some(p::Knows::new("v2.1.0".into(), "ab12".into()));
        let told = |socket| super::app_end(AppReply::Facts(facts.clone()), socket);
        assert_eq!(told(Socket::Console), Ok(cred::end_app_whole(&facts)));
        for socket in [
            Socket::Cycle,
            Socket::Dispatch,
            Socket::Mcp,
            Socket::PluginGate,
        ] {
            let end = told(socket).expect("the facts");
            assert_eq!(end, cred::end_app(&facts), "{socket:?}");
            assert_eq!(cred::of_app(&end).expect("they read").knows, None);
        }
        let app_end = |reply| super::app_end(reply, Socket::Console);
        assert_eq!(app_end(AppReply::SignedOut), Err(p::Outcome::SignedOut));
        let at = p::At::new(1_800_000_000);
        let spent = Err(p::Outcome::Spent {
            pool: p::Pool::Calls,
            until: at,
        });
        assert_eq!(app_end(AppReply::Spent(at)), spent);
        assert_eq!(
            app_end(AppReply::NotYet),
            Err(p::Outcome::Refused(p::Refusal::Unsupported))
        );
        let down = Err(p::Outcome::Unavailable {
            why: p::Passing::Unreachable,
            sent: Sent::No,
        });
        assert_eq!(app_end(AppReply::Unreachable(Sent::No, Cause::Down)), down);
        for cause in [Cause::NotInstalled, Cause::NotAllowed] {
            assert_eq!(
                app_end(AppReply::Unreachable(Sent::Maybe, cause)),
                Err(p::Outcome::Forbidden),
                "{cause}"
            );
        }
        assert_eq!(
            app_end(AppReply::Unread),
            Err(p::Outcome::Unread(p::Unread::Inconsistent))
        );
    }
}
