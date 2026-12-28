//! Whether the host's clock can be trusted: what the system says of it.
//! The time itself is [`crate::time`]'s.

use std::time::Duration;

use crate::call;

/// How long the system may take to answer.
const BOUND: Duration = Duration::from_secs(5);

/// Whether the system says that its clock is synchronised with a time
/// service. No answer is no.
pub fn synchronised() -> bool {
    let args = ["show", "--property=NTPSynchronized", "--value"].map(str::to_string);
    let ran = call::run("timedatectl", &args, BOUND);
    ran.ok() && ran.out.trim() == "yes"
}
