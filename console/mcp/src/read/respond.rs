//! One request and its answer, without the network. The checks run in the
//! order of the specification ("Refusals"), and the first that fails answers.

use super::log_places::{Held, LogPlaces};
use super::refusal::{Refusal, Source};
use super::request::Head;
use super::routes::Route;
use super::told::AccessLog;
use super::{facts, routes};
use crate::http::reason;
use crate::logs::Log;
use crate::tools::Dirs;
use tehas_core::read_access::{KeyId, Kind, LogWord, RunId, Seen};
use tehas_core::read_folder::ReadFolder;
use tehas_core::read_keys;
use tehas_core::time::civil_from_days;

/// What the answers are made from: four folders of the factory, the places of
/// those that read a log, and who hears of it.
pub struct Factory {
    pub dirs: Dirs,
    pub keys: ReadFolder,
    pub logs: LogPlaces,
    pub access: AccessLog,
}

/// An answer, whole before its first byte is sent.
pub(super) struct Answer<'a> {
    status: u16,
    kind: &'static str,
    more: &'static [(&'static str, &'static str)],
    body: Vec<u8>,
    /// The place of a log's answer.
    held: Option<Held<'a>>,
    /// What the access log says of it.
    pub(super) seen: Seen,
}

impl From<Refusal> for Answer<'_> {
    fn from(why: Refusal) -> Self {
        Answer {
            status: why.status(),
            kind: "application/problem+json",
            more: why.headers(),
            body: why.body(),
            held: None,
            seen: why.seen(),
        }
    }
}

impl<'a> Answer<'a> {
    /// The bytes that are sent at `now`, and the place to keep until the last
    /// of them is sent.
    pub(super) fn bytes(self, now: i64) -> (Vec<u8>, Option<Held<'a>>) {
        let mut head = format!(
            "HTTP/1.1 {} {}\r\nDate: {}\r\nContent-Type: {}\r\nContent-Length: {}\r\n\
             Cache-Control: no-store\r\nConnection: close\r\n",
            self.status,
            reason(self.status),
            date(now),
            self.kind,
            self.body.len()
        );
        for (name, value) in self.more {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str("\r\n");
        let mut bytes = head.into_bytes();
        bytes.extend(self.body);
        (bytes, self.held)
    }
}

/// The answer to the request with this `head`, which has not its blank line.
/// `take` gives the place of a reader for a good key's id, or refuses it. The
/// place stays with the caller until the answer is sent.
pub(super) fn respond<'a, P>(
    factory: &'a Factory,
    head: &[u8],
    now: i64,
    take: impl FnOnce(&str) -> Result<P, Refusal>,
) -> (Answer<'a>, Option<P>) {
    let mut place = None;
    let mut seen = Seen::default();
    let take = |id: &str| {
        place = Some(take(id)?);
        Ok(())
    };
    let said = Head::read(head)
        .ok_or(Refusal::BadRequest)
        .and_then(|head| facts_for(factory, &head, now, take, &mut seen));
    let answer = match said {
        Ok((body, held)) => Answer {
            status: 200,
            kind: "application/json",
            more: &[],
            body,
            held,
            seen: Seen {
                status: 200,
                ..seen
            },
        },
        Err(why) => Answer {
            seen: Seen {
                status: why.status(),
                refused: Kind::of(why.kind()),
                ..seen
            },
            ..why.into()
        },
    };
    (answer, place)
}

/// The body of a good answer. `seen` learns the key once it is proven, the route
/// once it is found, and the run of a log once that is found.
fn facts_for<'a>(
    factory: &'a Factory,
    head: &Head,
    now: i64,
    take: impl FnOnce(&str) -> Result<(), Refusal>,
    seen: &mut Seen,
) -> Result<(Vec<u8>, Option<Held<'a>>), Refusal> {
    if head.from_page {
        return Err(Refusal::Browser);
    }
    let reader = read_keys::check(&factory.keys, head.authorization, now).inspect_err(|why| {
        if let read_keys::Refusal::Ended { id, .. } = why {
            seen.key = KeyId::of(id);
        }
    })?;
    seen.key = KeyId::of(reader.id());
    take(reader.id())?;
    if head.method != "GET" {
        return Err(Refusal::Method);
    }
    let found = routes::find(head.path).ok_or(Refusal::NoRoute)?;
    seen.route = found.route().said();
    let asked = found.open(&reader)?.ask(head.query)?;
    let mut held = None;
    let turn = |log: &Log| {
        seen.log = RunId::of(log.id()).zip(LogWord::of(log.word()));
        let (turn, place) = factory.logs.take(reader.id())?;
        held = Some(place);
        Ok(turn)
    };
    let turn_for_size = || factory.logs.take_for_size(reader.id());
    let body = facts::answer(&factory.dirs, &asked, turn, turn_for_size)?;
    // Who read it is on the host's disk before the first byte is sent.
    if asked.route() == Route::Log {
        let kept = match (&seen.key, &seen.log) {
            (Some(key), Some((run, file))) => factory.access.keeps(key, run, *file),
            _ => false,
        };
        if !kept {
            return Err(Refusal::NoSource(Source::ReadLog));
        }
    }
    Ok((body, held))
}

/// `t` as the `Date` of an answer (RFC 9110, 5.6.7).
fn date(t: i64) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let (days, s) = (t.div_euclid(86_400), t.rem_euclid(86_400));
    let (year, month, day) = civil_from_days(days);
    format!(
        "{}, {day:02} {} {year:04} {:02}:{:02}:{:02} GMT",
        DAYS[days.rem_euclid(7) as usize],
        MONTHS[(month - 1) as usize],
        s / 3600,
        s % 3600 / 60,
        s % 60
    )
}

#[cfg(test)]
mod tests;
