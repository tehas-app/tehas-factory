//! The read interface (docs/specs/2026-12-24-read-interface.md): what a
//! factory answers programs over HTTPS, by the program `tehas-read`. The facts
//! are the tools' own, read by the same functions ([`crate::tools`]).
//!
//! - [`refusal`]: every kind of refusal, its status and its sentence.
//! - `request`: the bytes of a request, read strictly.
//! - [`routes`]: the one table of the routes, each with its right.
//!
//! No text of a client goes into an answer, an error or a log.

pub mod refusal;
mod request;
pub mod routes;
