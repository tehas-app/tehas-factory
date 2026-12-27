//! What a container's call does where the upstream refuses the supervisor's
//! lend, the scope word `cycle-lend`: the same request goes once more as
//! `session`, which every upstream knows and which is a part of the lend
//! (`tehas_adapter_api::stamp::narrower`).
//!
//! Two answers of the upstream's own mean it: a 403 whose error header says
//! `permissions`, the App's installation does not hold all of the word's
//! list, or `scope`, the upstream does not know the word. It gives both
//! before it asks the site for a token, so nothing of the request went to the
//! site, and a write may go again. The site's answers come without that
//! header, for the upstream passes on a fixed list of others, so a refusal of
//! the site's, like every other answer and every fault, is the call's end.
//!
//! The refusal is remembered for [`AGAIN`], for every pass of this process and
//! on no disk. After it one request asks the lend again, and the others keep
//! the narrower word until that one is answered.

use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use hyper::StatusCode;
use tehas_adapter_api::http::grant::Credential;
use tehas_adapter_api::http::wire::{Fault, Incoming, Outgoing};

use super::mint::refusal_word;

/// How long a refusal is remembered before the lend is asked once more.
pub(super) const AGAIN: Duration = Duration::from_secs(60 * 60);

/// Why the upstream refused the lend.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Why {
    /// The App's installation lacks a permission of it.
    Permissions,
    /// The upstream does not know its word.
    Word,
}

impl Why {
    /// The operator's line. The upstream does not say which permission is
    /// missing, so the line names the three the narrower word goes without.
    fn line(self) -> &'static str {
        match self {
            Why::Permissions => "the upstream refuses the scope cycle-lend: the installation of the adapter's app may lack read on Actions, Checks or Commit statuses. The calls of containers go as session, without those reads; cycle-lend is tried again in an hour",
            Why::Word => "the upstream does not know the scope cycle-lend: the industry beside this host has to be upgraded. The calls of containers go as session, without the reads of Actions, Checks and Commit statuses; cycle-lend is tried again in an hour",
        }
    }
}

/// The operator's line where the lend is taken again.
const BACK: &str =
    "the upstream takes the scope cycle-lend again: the calls of containers have its reads";

/// The refusal in force, and when the lend is asked again.
struct Fallen {
    why: Why,
    until: Instant,
}

/// The word a request goes under first.
enum First {
    /// The lend: no refusal is known.
    Lend,
    /// The lend, by the one request that tries it after [`AGAIN`].
    Again,
    /// The narrower one.
    Narrower,
}

/// Whether the upstream refused the lend, shared by every pass.
pub(super) struct Narrow {
    fallen: Mutex<Option<Fallen>>,
    clock: Box<dyn Fn() -> Instant + Send + Sync>,
    tell: Box<dyn Fn(&str) + Send + Sync>,
}

impl Default for Narrow {
    fn default() -> Narrow {
        Narrow::with(
            Box::new(Instant::now),
            Box::new(|line| eprintln!("tehas-adapter: {line}")),
        )
    }
}

impl Narrow {
    /// The memory over a clock and a log.
    pub(super) fn with(
        clock: Box<dyn Fn() -> Instant + Send + Sync>,
        tell: Box<dyn Fn(&str) + Send + Sync>,
    ) -> Narrow {
        Narrow {
            fallen: Mutex::new(None),
            clock,
            tell,
        }
    }

    /// `out` sent by `once`, and once more under its narrower bound where the
    /// upstream refused the first. A request with no such bound goes once.
    pub(super) fn sent(
        &self,
        out: &Outgoing<'_>,
        mut once: impl FnMut(&Outgoing<'_>) -> Result<Incoming, Fault>,
    ) -> Result<Incoming, Fault> {
        let Some(narrower) = out.narrower.filter(|_| out.class == Credential::Factory) else {
            return once(out);
        };
        let less = Outgoing {
            bound: Some(narrower),
            narrower: None,
            ..*out
        };
        let first = self.first();
        if matches!(first, First::Narrower) {
            return once(&less);
        }
        let got = once(out);
        if let Some(why) = refused(&got) {
            self.fell(why);
            return once(&less);
        }
        if matches!(first, First::Again) {
            self.tried(&got);
        }
        got
    }

    fn held(&self) -> MutexGuard<'_, Option<Fallen>> {
        self.fallen.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The word the next request goes under. The one that is told to try
    /// again puts the next try off, so no other tries beside it.
    fn first(&self) -> First {
        let now = (self.clock)();
        match self.held().as_mut() {
            None => First::Lend,
            Some(fallen) if now < fallen.until => First::Narrower,
            Some(fallen) => {
                fallen.until = now + AGAIN;
                First::Again
            }
        }
    }

    /// The upstream refused the lend: told once for each cause.
    fn fell(&self, why: Why) {
        let until = (self.clock)() + AGAIN;
        let before = self.held().replace(Fallen { why, until });
        if before.is_none_or(|before| before.why != why) {
            (self.tell)(why.line());
        }
    }

    /// The end of the one try that was not refused: an answer of the site's
    /// says that the lend is taken again. Anything else says nothing of it,
    /// and the next request tries.
    fn tried(&self, got: &Result<Incoming, Fault>) {
        let taken = matches!(got, Ok(answer) if refusal_word(&answer.headers).is_none());
        if taken {
            *self.held() = None;
            (self.tell)(BACK);
        } else if let Some(fallen) = self.held().as_mut() {
            fallen.until = (self.clock)();
        }
    }
}

/// Why the upstream itself refused the word of a request, by its own error
/// header, given once and on a 403 alone; None for every other end.
fn refused(got: &Result<Incoming, Fault>) -> Option<Why> {
    let answer = got.as_ref().ok()?;
    let named = answer
        .headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("tehas-upstream-error"))
        .count();
    if answer.status != StatusCode::FORBIDDEN.as_u16() || named != 1 {
        return None;
    }
    match refusal_word(&answer.headers)?.as_str() {
        "permissions" => Some(Why::Permissions),
        "scope" => Some(Why::Word),
        _ => None,
    }
}
