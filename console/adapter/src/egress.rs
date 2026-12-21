//! The host's way out (plugin spec 5.2, 10.4): with
//! `TEHAS_ADAPTER_UPSTREAM` set, every request the gate lets go leaves
//! through that upstream and nowhere else; with none named, the direct
//! wire dials the hosts of the vetted entry itself. `config` is the one
//! module that holds every TLS and HTTP setting of the upstream client
//! and builds it; `direct` builds the direct client from the entry and
//! dials through the shared client of `config::send`; `addr` holds the
//! addresses neither way dials. Which of the two a pass gets is decided
//! once, by the setting that exists: neither falls back to the other.

pub mod addr;
pub mod config;
pub mod direct;

/// The host's way out, whichever it is: the upstream's client where the
/// settings name an upstream, the direct client of the entry's hosts
/// where they name none.
#[derive(Clone)]
pub enum Way {
    /// Every request leaves through the upstream and nowhere else.
    Upstream(config::Upstream),
    /// Every request leaves for a host of the vetted entry, the
    /// handshake held to the roots compiled into this binary.
    Direct(direct::Direct),
}
