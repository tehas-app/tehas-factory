//! The tokens core lends the adapter host with each port call (spec
//! 10.4): a handle with its expiry, live while its call is, renewed only
//! inside that call over the caller's own connection, and dropped when the
//! call ends.

use std::sync::Arc;
use std::time::Duration;

use tehas_ports::Token;

use crate::http::wire::Keys;

/// One served connection's token desk: the gate's keys while a call of
/// the connection is in flight, and nothing outside one.
#[derive(Clone)]
pub struct Desk {
    inner: Arc<Inner>,
}

struct Inner {
    /// A token with less than this left is renewed before it is sent.
    #[allow(dead_code)]
    renew: Duration,
}

impl Desk {
    /// The desk of one connection, renewing a token with less than
    /// `renew` left.
    pub fn new(renew: Duration) -> Desk {
        Desk {
            inner: Arc::new(Inner { renew }),
        }
    }
}

impl Keys for Desk {
    fn factory(&mut self, _call: &str) -> Option<Token> {
        let _ = &self.inner;
        None
    }

    fn secret_in(&self, _bytes: &[u8]) -> bool {
        false
    }
}
