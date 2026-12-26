//! Which run of the release gate counts for which tag. Two ask: the tagging
//! command before it makes a tag (src/tag/lane.rs), and the release workflow
//! before it builds. A tag stays, so the command may take no run that the
//! workflow then refuses: both laws hold this one table.

pub const FULL: &str = "release-gate {} with proofs and property tests";
pub const BARE: &str = "release-gate {} without proofs";

#[derive(Debug)]
pub struct Case {
    pub tag: &'static str,
    /// The branch the command tags on.
    pub on: &'static str,
    /// The run: its title, `{}` for the commit, the branch it was started
    /// on, and how its newest attempt stands.
    pub title: &'static str,
    pub branch: &'static str,
    pub status: &'static str,
    pub conclusion: &'static str,
    /// Whether release-gate.yml at the run's own head is the blob of the
    /// tagged commit; None when it cannot be read.
    pub file: Option<bool>,
    /// Whether it counts for the command, which knows the branch it tags on,
    /// and for the workflow, which knows the tag alone.
    pub tool: bool,
    pub job: bool,
}

type Row = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    bool,
    bool,
);

const fn case(row: Row, status: &'static str, conclusion: &'static str) -> Case {
    let (tag, on, title, branch, tool, job) = row;
    Case {
        tag,
        on,
        title,
        branch,
        status,
        conclusion,
        file: Some(true),
        tool,
        job,
    }
}

const fn green(row: Row) -> Case {
    case(row, "completed", "success")
}

/// A green run with another workflow file, or one that cannot be read.
const fn with(file: Option<bool>, row: Row) -> Case {
    let mut case = green(row);
    case.file = file;
    case
}

pub const CASES: [Case; 36] = [
    green(("v2.4.0", "main", FULL, "main", true, true)),
    green(("v2.4.0-rc.1", "main", FULL, "main", true, true)),
    green(("v2.4.0", "main", BARE, "main", false, false)),
    green(("v2.4.0-rc.1", "main", BARE, "main", false, false)),
    green(("v2.4.0", "main", FULL, "v2.4", false, false)),
    green(("v2.4.0-rc.1", "main", FULL, "v2.4", false, false)),
    green(("v2.4.0", "main", FULL, "feature", false, false)),
    green(("v2.4.0-alpha.1", "main", BARE, "main", true, true)),
    green(("v2.4.0-beta.2", "main", FULL, "main", true, true)),
    green(("v2.4.0-alpha.1", "v2.4", BARE, "v2.4", true, true)),
    green(("v2.4.0-beta.2", "v2.4", FULL, "v2.4", true, true)),
    green(("v2.4.0-alpha.1", "main", BARE, "feature", false, false)),
    green(("v2.4.0-alpha.1", "v2.4", BARE, "v2.3", false, false)),
    green((
        "v2.2.0-alpha.1",
        "v22_riphub",
        BARE,
        "v22_riphub",
        true,
        true,
    )),
    green(("v2.2.0-alpha.1", "v22_riphub", BARE, "v2.2", false, false)),
    green(("v2.3.1", "v2.3", FULL, "v2.3", true, true)),
    green(("v2.3.1", "main", FULL, "main", true, true)),
    green(("v2.3.1", "v2.3", BARE, "v2.3", false, false)),
    green(("v2.3.1", "v2.3", FULL, "v2.4", false, false)),
    // The one place where the workflow takes more: the other branch the tag
    // may stand on, while its file is the same.
    green(("v2.3.1", "v2.3", FULL, "main", false, true)),
    green(("v2.4.0-beta.2", "main", BARE, "v2.4", false, true)),
    // The branch has another file by now, or another ref has its name.
    with(Some(false), ("v2.4.0", "main", FULL, "main", false, false)),
    with(
        Some(false),
        ("v2.4.0-alpha.1", "v2.4", BARE, "v2.4", false, false),
    ),
    with(Some(false), ("v2.3.1", "v2.3", FULL, "v2.3", false, false)),
    with(Some(false), ("v2.3.1", "v2.3", FULL, "main", false, false)),
    with(
        Some(false),
        ("v2.4.0-beta.2", "main", BARE, "v2.4", false, false),
    ),
    with(None, ("v2.4.0", "main", FULL, "main", false, false)),
    with(None, ("v2.3.1", "v2.3", FULL, "v2.3", false, false)),
    with(None, ("v2.3.1", "v2.3", FULL, "main", false, false)),
    // Another commit, or a title that only holds the right one.
    green((
        "v2.4.0",
        "main",
        "release-gate decaf00 with proofs and property tests",
        "main",
        false,
        false,
    )),
    green((
        "v2.4.0",
        "main",
        "x release-gate {} with proofs and property tests",
        "main",
        false,
        false,
    )),
    green((
        "v2.4.0-alpha.1",
        "main",
        "release-gate {}",
        "main",
        false,
        false,
    )),
    // How the newest attempt of the run ended.
    case(
        ("v2.4.0", "main", FULL, "main", false, false),
        "completed",
        "failure",
    ),
    case(
        ("v2.4.0", "main", FULL, "main", false, false),
        "completed",
        "cancelled",
    ),
    case(
        ("v2.4.0", "main", FULL, "main", false, false),
        "in_progress",
        "",
    ),
    case(
        ("v2.4.0-alpha.1", "main", BARE, "main", false, false),
        "completed",
        "failure",
    ),
];
