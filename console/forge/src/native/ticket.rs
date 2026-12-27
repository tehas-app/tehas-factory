//! What the commands read of tickets.

use std::num::NonZeroU64;

use tehas_ports::{Bound, KeyText, TicketKey};

use super::verbs::{limit, one, ready, state, verb, JSON, LIMIT, STATE};
use super::{Answer, Given, Stop, Verb};
use crate::calls;
use crate::Io;

pub const VERBS: &[Verb] = &[
    verb(
        "ticket",
        "marks",
        None,
        &[JSON, LIMIT],
        "the marks the project has; more than the limit, 100 without one, is unread and never cut",
        marks,
    ),
    verb(
        "ticket",
        "recent",
        None,
        &[JSON, LIMIT, STATE],
        "the tickets that changed last, open ones without a state, 100 without a limit; more says there are others",
        recent,
    ),
    verb(
        "ticket",
        "view",
        Some("KEY"),
        &[JSON],
        "a ticket, without its history",
        view,
    ),
];

fn marks(given: &Given<'_>, io: &mut Io<'_>) -> Result<Answer, Stop> {
    one(&ready(calls::marks(Bound::from(limit(given)?)))?, io)
}

fn recent(given: &Given<'_>, io: &mut Io<'_>) -> Result<Answer, Stop> {
    one(&ready(calls::recent(state(given)?, limit(given)?))?, io)
}

fn view(given: &Given<'_>, io: &mut Io<'_>) -> Result<Answer, Stop> {
    one(&ready(calls::ticket(&key(given)?))?, io)
}

/// A key of digits alone is a ticket's number.
fn key(given: &Given<'_>) -> Result<TicketKey, Stop> {
    let digits = given.about.bytes().all(|b| b.is_ascii_digit());
    let key = if digits {
        let number = given.about.parse::<NonZeroU64>().ok();
        number.map(TicketKey::Number)
    } else {
        KeyText::new(given.about).ok().map(TicketKey::Key)
    };
    key.ok_or_else(|| Stop::Usage(format!("'{}' is no ticket's key", given.about)))
}
