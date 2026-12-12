//! The host's way out toward an upstream (plugin spec 5.2, 10.4): with
//! `TEHAS_ADAPTER_UPSTREAM` set, every request the gate lets go leaves
//! through that upstream and nowhere else. `config` is the one module that
//! holds every TLS and HTTP setting of the client and builds it.

pub mod config;
