//! The hostile test kit of plugin spec 10.10 for the adapter path, and
//! the laws of the part 11 threat model that run on it (tehas-factory
//! #3351). The kit is the fake supplier and fake upstream that attack,
//! seeded from the egress laws' own loopback fake, and the chain that
//! runs them end to end in process: the caller of 10.5, the served
//! adapter host, the host's gate, the real egress client, the fake.
//!
//! Where an attack is already pinned by a named law elsewhere, the kit
//! law cites it beside its own name and proves the same attack through
//! the chain; the report maps every part 11 row to one of the two.

pub mod supplier;

mod chain;

pub use chain::*;

pub mod answers;
pub mod frames;
pub mod graphql;
pub mod h2;
pub mod idempotency;
pub mod impersonation;
pub mod instances;
pub mod proxy;
pub mod redirects;
pub mod tokens;
