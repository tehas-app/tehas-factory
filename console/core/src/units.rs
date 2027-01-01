//! The systemd units tehas names by number.

use std::fmt::Display;

/// `tehas-plan-<n>.service`: the unit of a planning turn of issue `n`.
pub fn plan(n: impl Display) -> String {
    format!("tehas-plan-{n}.service")
}

/// Whether what a cgroup file of /proc says, `cgroups`, is in `unit`.
pub fn is_in(cgroups: &str, unit: &str) -> bool {
    cgroups
        .lines()
        .filter_map(|l| l.splitn(3, ':').nth(2))
        .any(|path| path.split('/').any(|part| part == unit))
}

/// `tehas-cycle@<n>.service`: the unit of the cycle of issue `n`.
pub fn cycle(n: impl Display) -> String {
    format!("tehas-cycle@{n}.service")
}
