//! The words of a plugin's run as the state store's `plugin_runs` keeps
//! them: its kind and what started it.

/// The kind of a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Refresh,
    Hook,
    /// One call of a tool, attached, kept nowhere.
    Call,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Refresh => "refresh",
            Kind::Hook => "hook",
            Kind::Call => "call",
        }
    }
}

/// What started a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    /// The tick saw the default branch move.
    Timer,
    /// A person on the host.
    Host,
    /// A press of the view's button.
    Action,
    /// A cycle left a pull request.
    Cycle,
    /// A chat called a tool.
    Chat,
    /// An outside agent called a tool through the MCP server.
    Mcp,
}

impl Trigger {
    pub fn word(self) -> &'static str {
        match self {
            Trigger::Timer => "timer",
            Trigger::Host => "host",
            Trigger::Action => "action",
            Trigger::Cycle => "cycle",
            Trigger::Chat => "chat",
            Trigger::Mcp => "mcp",
        }
    }
}
