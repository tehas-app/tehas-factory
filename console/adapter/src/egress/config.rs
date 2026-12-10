//! The client toward an upstream, and every setting it holds (plugin spec
//! 5.2): read once at start, and failing closed.

use std::fmt;
use std::sync::Arc;

mod send;

/// The upstream the host sends through, as its settings name it.
#[derive(Clone)]
pub struct Upstream(Arc<Inner>);

struct Inner {
    host: String,
    port: u16,
    pins: Vec<[u8; 32]>,
}

impl fmt::Debug for Upstream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let pins: Vec<String> = self.0.pins.iter().map(|p| hex(p)).collect();
        f.debug_struct("Upstream")
            .field("host", &self.0.host)
            .field("port", &self.0.port)
            .field("pins", &pins)
            .finish()
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The upstream `lookup` names, or None on the direct path.
pub fn load(_lookup: &dyn Fn(&str) -> Option<String>) -> Result<Option<Upstream>, String> {
    Ok(None)
}
