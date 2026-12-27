//! What the commands write to a change.

use tehas_ports::ChangeNo;

use super::verbs::{body, no_number, number, one, ready, verb, BODY, JSON};
use super::{Answer, Given, Stop, Verb};
use crate::calls;
use crate::Io;

pub const VERBS: &[Verb] = &[verb(
    "change",
    "comment",
    Some("N"),
    &[BODY, JSON],
    "write a comment on a change",
    change_comment,
)];

fn change_comment(given: &Given<'_>, io: &mut Io<'_>) -> Result<Answer, Stop> {
    let no = number(given)
        .and_then(ChangeNo::new)
        .ok_or_else(|| no_number(given))?;
    one(&ready(calls::comment_change(no, &body(given, io)?))?, io)
}
