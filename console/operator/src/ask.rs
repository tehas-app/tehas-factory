//! How a gate reads one ask of the operator (docs/specs/
//! 2026-11-25-plugins-operator-floating.md, part 1.2; decision 32, and the
//! rule of #4219 that ties a reply to its ask). The asker asks the door
//! once over the wire of `tehas_core::plugin::door` and reads back the
//! run's answer's bytes, or the way the ask ended with none: `gate_of`
//! is the one reading of that ending, so no caller shapes the hold on its
//! own and lets a failure through. The wire, its ask and its answer, the
//! door's endings and this one reading of them all stand in core beside
//! the gate; this module stays the single place the chain names them,
//! and the laws are in `tests/it/ask_laws.rs` and `tests/it/service_laws.rs`.

pub use tehas_core::plugin::door::{ask, connect, gate_of};
