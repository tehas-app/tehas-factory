//! One request and its answer, without the network. The checks run in the
//! order of the specification ("Refusals"), and the first that fails answers.

use super::refusal::Refusal;
use super::request::Head;
use super::{facts, routes};
use crate::http::reason;
use crate::tools::Dirs;
use tehas_core::read_folder::ReadFolder;
use tehas_core::read_keys;
use tehas_core::time::civil_from_days;

/// What the answers are made from: four folders of the factory.
pub struct Factory {
    pub dirs: Dirs,
    pub keys: ReadFolder,
}

/// An answer, whole before its first byte is sent.
pub(super) struct Answer {
    status: u16,
    kind: &'static str,
    more: &'static [(&'static str, &'static str)],
    body: Vec<u8>,
}

impl From<Refusal> for Answer {
    fn from(why: Refusal) -> Answer {
        Answer {
            status: why.status(),
            kind: "application/problem+json",
            more: why.headers(),
            body: why.body(),
        }
    }
}

impl Answer {
    /// The bytes that are sent at `now`.
    pub(super) fn bytes(self, now: i64) -> Vec<u8> {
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
        bytes
    }
}

/// The answer to the request with this `head`, which has not its blank line.
/// `take` gives the place of a reader for a good key's id, or refuses it. The
/// place stays with the caller until the answer is sent.
pub(super) fn respond<P>(
    factory: &Factory,
    head: &[u8],
    now: i64,
    take: impl FnOnce(&str) -> Result<P, Refusal>,
) -> (Answer, Option<P>) {
    let mut place = None;
    let take = |id: &str| {
        place = Some(take(id)?);
        Ok(())
    };
    let said = Head::read(head)
        .ok_or(Refusal::BadRequest)
        .and_then(|head| facts_for(factory, &head, now, take));
    let answer = match said {
        Ok(body) => Answer {
            status: 200,
            kind: "application/json",
            more: &[],
            body,
        },
        Err(why) => why.into(),
    };
    (answer, place)
}

fn facts_for(
    factory: &Factory,
    head: &Head,
    now: i64,
    take: impl FnOnce(&str) -> Result<(), Refusal>,
) -> Result<Vec<u8>, Refusal> {
    if head.from_page {
        return Err(Refusal::Browser);
    }
    let reader = read_keys::check(&factory.keys, head.authorization, now)?;
    take(reader.id())?;
    if head.method != "GET" {
        return Err(Refusal::Method);
    }
    let found = routes::find(head.path).ok_or(Refusal::NoRoute)?;
    let asked = found.open(&reader)?.ask(head.query)?;
    facts::answer(&factory.dirs, &asked)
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
