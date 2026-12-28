//! The routes that are served, each written once: its address, its right, its
//! parameters and the schema of its answer. A route without one of them does
//! not compile, and there is no answer for "any other".

use super::refusal::Source;
use tehas_core::read_keys::Right;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Status,
    Issues,
    Endings,
    Events,
    Decisions,
    Stop,
}

/// A parameter after the `?`, and what it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parameter {
    Text(&'static str),
    Whole(&'static str),
}

impl Route {
    pub const ALL: [Route; 6] = [
        Route::Status,
        Route::Issues,
        Route::Endings,
        Route::Events,
        Route::Decisions,
        Route::Stop,
    ];

    /// The one table from a route to its right.
    pub const fn right(self) -> Right {
        match self {
            Route::Status | Route::Issues | Route::Endings => Right::Status,
            Route::Events | Route::Decisions => Right::Events,
            Route::Stop => Right::Runs,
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
            Route::Stop => "/v1/issues/{n}/stop",
        }
    }

    pub const fn parameters(self) -> &'static [Parameter] {
        match self {
            Route::Status | Route::Endings | Route::Stop => &[],
            Route::Issues => &[Parameter::Text("stage")],
            Route::Events => &[Parameter::Text("after"), Parameter::Whole("limit")],
            Route::Decisions => &[Parameter::Whole("limit")],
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
            Route::Stop => "read-stop",
        }
    }

    /// Where its facts are, for an answer that does not fit its schema.
    pub const fn source(self) -> Source {
        match self {
            Route::Status | Route::Issues | Route::Endings => Source::Live,
            Route::Events | Route::Decisions => Source::Logs,
            Route::Stop => Source::Runs,
        }
    }
}
