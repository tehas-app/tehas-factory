//! The objects of a plugin's runs as the commands of the feature
//! `plugin-runs` print them (api/plugin-run.schema.json and the others
//! beside it). Nothing fills them yet: the feature is still being built.

use serde::{Deserialize, Serialize};

/// `tehas plugin run --json` and `tehas plugin press --json`: the run the
/// command made. `A` is the plugin's answer, which is the reader's to type.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PluginRun<A> {
    pub api: u32,
    pub plugin: String,
    pub run: Run,
    pub answer: Option<A>,
}

/// `tehas plugin runs --json`: the last runs, newest first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PluginRuns {
    pub api: u32,
    pub plugin: String,
    /// Why the plugin is paused.
    pub paused: Option<String>,
    pub schedule: Option<Schedule>,
    pub runs: Vec<Run>,
}

/// `tehas plugin output --json`: the last good output.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PluginOutput {
    pub api: u32,
    pub plugin: String,
    pub run: Option<OutputOf>,
    pub files: Vec<OutputFile>,
}

/// One file of an output, by its name in the run's out folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutputFile {
    pub name: String,
    pub text: String,
}

/// `tehas plugin view --json`: the files of one view at the approved commit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PluginView {
    pub api: u32,
    pub plugin: String,
    pub commit: String,
    pub dist_sha256: String,
    pub view: String,
    pub entry: String,
    pub open: Open,
    pub version: String,
    pub files: Vec<ViewFile>,
}

/// One run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub id: String,
    pub commit: String,
    pub trigger: Why,
    pub started: String,
    pub ended: Option<String>,
    /// None while it runs.
    pub result: Option<Ended>,
    pub why: Option<String>,
    pub tokens: u64,
}

/// Why a run started, in the words of its ctx.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Why {
    Clock,
    Press,
    Once,
    Hook,
    Gate,
    Call,
}

/// How a run ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ended {
    Done,
    Failed,
    Timeout,
    /// The operator or the host went away under it.
    Lost,
}

/// When a plugin runs with no person present.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Schedule {
    pub word: String,
    pub zone: String,
    pub next: Vec<String>,
}

/// The run an output is of, and when it ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutputOf {
    pub id: String,
    pub at: String,
}

/// How a view opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Open {
    Dock,
    Page,
    Full,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewFile {
    pub path: String,
    pub sha256: String,
    pub bytes: u64,
}
