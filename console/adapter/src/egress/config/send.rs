//! One request out through the upstream, and its answer back.

use tehas_adapter_api::http::wire::{Cause, Fault, Incoming, Outgoing, Wire};
use tehas_ports::Sent;

use super::Upstream;

impl Wire for Upstream {
    fn send(&mut self, _out: &Outgoing<'_>) -> Result<Incoming, Fault> {
        Err(Fault::Upstream(Sent::No, Cause::Down))
    }
    fn upstream(&self) -> bool {
        true
    }
}
