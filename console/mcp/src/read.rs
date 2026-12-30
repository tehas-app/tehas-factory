//! The read interface (docs/specs/2026-12-24-read-interface.md): what a
//! factory answers programs over HTTPS, by the program `tehas-read`. The facts
//! are the tools' own, read by the same functions ([`crate::tools`]).
//!
//! - [`refusal`]: every kind of refusal, its status and its sentence.
//! - `request`: the bytes of a request, read strictly.
//! - [`routes`]: the one table of the routes, each with its right.
//! - `schema` and `facts`: what a route answers, held to its schema.
//! - `respond`: one request and its answer, without the network.
//! - `places`: who has a place, and who goes when there is none.
//! - `log_places`: who reads a log, and how many of their answers there are.
//! - `told`: what the part on the host hears of the requests, and its word that
//!   a log may be given.
//! - `tls` and `serve`: the certificate and the connections.
//! - [`program`]: the command.
//! - [`probe`]: whether the server answers, asked by the health run.
//!
//! No text of a client goes into an answer, an error or a log.

mod facts;
mod log_places;
mod places;
pub mod probe;
pub mod program;
pub mod refusal;
mod request;
mod respond;
pub mod routes;
pub(crate) mod schema;
mod serve;
mod tls;
mod told;
#[cfg(test)]
mod world;

/// One line of the program's log. A log that cannot be written stops nothing.
pub fn say(what: &str) {
    use std::io::Write;
    let _ = writeln!(std::io::stderr(), "tehas-read: {what}");
}
