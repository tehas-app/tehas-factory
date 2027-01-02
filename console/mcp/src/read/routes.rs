//! The routes that are served, each written once: its address, its right, its
//! parameters and the schema of its answer. A route without one of them does
//! not compile, and there is no answer for "any other".

use super::refusal::{Refusal, Source, UNKNOWN};
use super::schema;
use crate::args::Args;
use crate::decisions::DecisionsArgs;
use crate::events::EventsArgs;
use crate::logs::LogArgs;
use crate::park::ParkArgs;
use crate::sessions::{ListArgs, OneArgs};
use crate::tools::{Call, IssuesArgs};
use serde_json::{json, Map, Value};
use tehas_core::read_keys::{self, Grant, Reader, Right};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Status,
    Issues,
    Endings,
    Events,
    Decisions,
    Runs,
    Run,
    Stop,
    Log,
}

/// A parameter after the `?`, and what it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parameter {
    Text(&'static str),
    Whole(&'static str),
}

impl Parameter {
    pub const fn name(self) -> &'static str {
        match self {
            Parameter::Text(name) | Parameter::Whole(name) => name,
        }
    }
}

impl Route {
    pub const ALL: [Route; 9] = [
        Route::Status,
        Route::Issues,
        Route::Endings,
        Route::Events,
        Route::Decisions,
        Route::Runs,
        Route::Run,
        Route::Stop,
        Route::Log,
    ];

    /// The one table from a route to its right.
    pub const fn right(self) -> Right {
        match self {
            Route::Status | Route::Issues | Route::Endings => Right::Status,
            Route::Events | Route::Decisions => Right::Events,
            Route::Runs | Route::Run | Route::Stop => Right::Runs,
            Route::Log => Right::Logs,
        }
    }

    /// Its address, with a word in braces for a part that is asked for. A log
    /// says this of a request and never the address it had.
    pub const fn address(self) -> &'static str {
        match self {
            Route::Status => "/v1/status",
            Route::Issues => "/v1/issues",
            Route::Endings => "/v1/endings",
            Route::Events => "/v1/events",
            Route::Decisions => "/v1/decisions",
            Route::Runs => "/v1/runs",
            Route::Run => "/v1/runs/{id}",
            Route::Stop => "/v1/issues/{n}/stop",
            Route::Log => "/v1/runs/{id}/logs/{file}",
        }
    }

    pub const fn parameters(self) -> &'static [Parameter] {
        match self {
            Route::Status | Route::Endings | Route::Run | Route::Stop => &[],
            Route::Issues => &[Parameter::Text("stage")],
            Route::Events => &[Parameter::Text("after"), Parameter::Whole("limit")],
            Route::Decisions => &[Parameter::Whole("limit")],
            Route::Runs => &[
                Parameter::Whole("issue"),
                Parameter::Text("kind"),
                Parameter::Text("outcome"),
                Parameter::Text("failureKind"),
                Parameter::Text("how"),
                Parameter::Text("image"),
                Parameter::Text("tehasVersion"),
                Parameter::Text("rukasVersion"),
                Parameter::Whole("limit"),
                Parameter::Text("before"),
            ],
            Route::Log => &[Parameter::Whole("offset"), Parameter::Whole("bytes")],
        }
    }

    /// The name of its schema in api/.
    pub const fn schema(self) -> &'static str {
        match self {
            Route::Status => "read-status",
            Route::Issues => "read-issues",
            Route::Endings => "read-endings",
            Route::Events => "read-events",
            Route::Decisions => "read-decisions",
            Route::Runs => "read-runs",
            Route::Run => "read-run",
            Route::Stop => "read-stop",
            Route::Log => "read-log",
        }
    }

    /// Where its facts are, for an answer that does not fit its schema.
    pub const fn source(self) -> Source {
        match self {
            Route::Status | Route::Issues | Route::Endings => Source::Live,
            Route::Events | Route::Decisions | Route::Log => Source::Logs,
            Route::Runs | Route::Run | Route::Stop => Source::Runs,
        }
    }

    /// What its tool calls a field at the top of the answer, and what the route calls
    /// it, where the two differ.
    pub(super) const fn renames(self) -> Option<(&'static str, &'static str)> {
        match self {
            Route::Runs => Some(("sessions", "runs")),
            Route::Run => Some(("session", "run")),
            Route::Stop => Some(("provider", "providerOutage")),
            Route::Status
            | Route::Issues
            | Route::Endings
            | Route::Events
            | Route::Decisions
            | Route::Log => None,
        }
    }

    /// Whether a renamed field stands under its tool's name too, until 3.0: a
    /// release has had that name for it.
    pub(super) const fn keeps_the_tools_name(self) -> bool {
        matches!(self, Route::Stop)
    }
}

/// A route that was asked for by its address. What stood in its parts in
/// braces, two at most, is read only once the key may open the route.
pub struct Found<'a> {
    route: Route,
    parts: [&'a str; 2],
}

/// The route at `path`, part by part and as it was sent: nothing is decoded,
/// and an empty part is no part.
pub fn find(path: &str) -> Option<Found<'_>> {
    Route::ALL.into_iter().find_map(|route| {
        let (mut own, mut sent) = (route.address().split('/'), path.split('/'));
        let mut parts = [""; 2];
        let mut free = parts.iter_mut();
        loop {
            match (own.next(), sent.next()) {
                (None, None) => return Some(Found { route, parts }),
                (Some(own), Some(text)) if own.starts_with('{') && !text.is_empty() => {
                    *free.next()? = text
                }
                (Some(own), Some(text)) if own == text => {}
                _ => return None,
            }
        }
    })
}

impl<'a> Found<'a> {
    pub fn route(&self) -> Route {
        self.route
    }

    /// The route opened by the right that [`Route::right`] has for it.
    pub fn open<'r>(self, reader: &'r Reader<'r>) -> Result<Opened<'r, 'a>, read_keys::Refusal> {
        let grant = reader.may(self.route.right())?;
        Ok(Opened { found: self, grant })
    }
}

/// A route that a key may read. [`Found::open`] alone makes it, so a route
/// whose right was not asked gives no answer.
pub struct Opened<'r, 'a> {
    found: Found<'a>,
    grant: Grant<'r>,
}

/// A question with all its parameters read. [`Opened::ask`] alone makes it.
pub struct Asked<'r> {
    route: Route,
    call: Call,
    _grant: Grant<'r>,
}

impl<'r> Opened<'r, '_> {
    /// The parameters read: the parts of the address first, then what stands
    /// after the `?`.
    pub fn ask(self, query: Option<&str>) -> Result<Asked<'r>, Refusal> {
        let route = self.found.route;
        let [part, second] = self.found.parts;
        let given = given(route.parameters(), query);
        let call = match route {
            Route::Status => given.map(|_| Call::ReadStatus)?,
            Route::Issues => Call::Issues(IssuesArgs::read(&given?)?),
            Route::Endings => given.map(|_| Call::Endings)?,
            Route::Events => Call::Events(EventsArgs::read(&given?)?),
            Route::Decisions => Call::Decisions(DecisionsArgs::read(&given?)?),
            Route::Runs => Call::ReadSessions(ListArgs::read(&given?)?, schema::of_a_listed_run()),
            Route::Run => {
                let read = OneArgs::read(&Args::from(json!({ "id": part })))?;
                given.map(|_| Call::ReadSession(read))?
            }
            Route::Stop => {
                let issue = Args::from(json!({ "issue": whole(part) }));
                // The tool calls it `issue`, and the address `n`.
                let read = ParkArgs::read(&issue).map_err(|_| Refusal::BadParameter("n"))?;
                given.map(|_| Call::Park(read))?
            }
            Route::Log => Call::Log(LogArgs::of_address(part, second)?.part(&given?)?),
        };
        Ok(Asked {
            route,
            call,
            _grant: self.grant,
        })
    }
}

impl Asked<'_> {
    pub fn route(&self) -> Route {
        self.route
    }

    pub(crate) fn call(&self) -> &Call {
        &self.call
    }
}

/// The parameters of a query by their names. One that `known` lacks, or that
/// is given twice, is refused.
fn given(known: &'static [Parameter], query: Option<&str>) -> Result<Args, Refusal> {
    let mut out = Map::new();
    for one in query
        .filter(|q| !q.is_empty())
        .into_iter()
        .flat_map(|q| q.split('&'))
    {
        let (sent, text) = one.split_once('=').unwrap_or((one, ""));
        let known = known.iter().find(|p| p.name() == sent);
        let known = known.ok_or(Refusal::BadParameter(UNKNOWN))?;
        let bad = Refusal::BadParameter(known.name());
        let value = match known {
            Parameter::Text(_) => decoded(text).map(Value::from),
            Parameter::Whole(_) => whole(text).map(Value::from),
        };
        let value = value.ok_or(bad.clone())?;
        if out.insert(known.name().to_string(), value).is_some() {
            return Err(bad);
        }
    }
    Ok(Args::from(Value::Object(out)))
}

/// A whole number as JSON writes one: digits alone, and no 0 before another.
fn whole(text: &str) -> Option<u64> {
    let formed =
        text.bytes().all(|b| b.is_ascii_digit()) && (text == "0" || !text.starts_with('0'));
    formed.then(|| text.parse().ok()).flatten()
}

/// A text with each %XX taken out once. A + stays one.
fn decoded(text: &str) -> Option<String> {
    let mut out = Vec::with_capacity(text.len());
    let mut rest = text.bytes();
    while let Some(b) = rest.next() {
        if b != b'%' {
            out.push(b);
            continue;
        }
        let mut digit = || char::from(rest.next()?).to_digit(16);
        let (high, low) = (digit()?, digit()?);
        out.push((high * 16 + low) as u8);
    }
    String::from_utf8(out).ok()
}
