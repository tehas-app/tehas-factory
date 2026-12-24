//! What the commands read of the project itself.

use super::verbs::{one, ready, verb, JSON};
use super::{Answer, Given, Stop, Verb};
use crate::calls;
use crate::Io;

pub const VERBS: &[Verb] = &[
    verb(
        "code",
        "facts",
        None,
        &[JSON],
        "the project: its name, its default branch, and whether it is public and archived",
        facts,
    ),
    verb(
        "code",
        "merge-ways",
        None,
        &[JSON],
        "the ways the project's settings let a change merge",
        merge_ways,
    ),
];

fn facts(_: &Given<'_>, io: &mut Io<'_>) -> Result<Answer, Stop> {
    one(&ready(calls::facts())?, io)
}

fn merge_ways(_: &Given<'_>, io: &mut Io<'_>) -> Result<Answer, Stop> {
    one(&ready(calls::merge_ways())?, io)
}
