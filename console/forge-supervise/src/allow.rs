//! The closed list of port methods a container may ask through
//! forge.sock: the methods of api/forge/subset.toml's rows of phase 1,
//! each the port word and the method word a frame names. A method no row
//! names is refused before anything is asked of the host, one added to a
//! port later too, until a row names it.
//!
//! Of the code host's writes the list holds a change's open, edit, comment
//! and draft; the one merge, which names its commit and its base, stands
//! under the merge grant alone. A row is here for a command of the
//! container's program (console/forge) that asks it: that crate's laws hold
//! the two to each other and name the few rows not asked yet. The board, the
//! mint and the credential port are on no row, and nor are a handle's `open`
//! and `drop`, which the supervisor makes itself, or a comment's edit.
//!
//! Four rows send nothing to the code host: the address of an item of the
//! project, the site's own reading of the project's page, and what the reads
//! of an issue and of a change do not tell. `args` holds the two addresses
//! to this project, and `lend` lends the four nothing.
//!
//! A write port's handle answers its read port's words too, as the host
//! asks them (`tehas_adapter_api::may`): a change is read on the write
//! handle before it is merged. So a write port admits the rows of its read
//! port beside its own.

use tehas_adapter_api::sockets::Port;

/// One row of the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub port: Port,
    pub method: &'static str,
    /// Whether the row stands under the merge grant alone.
    pub grant: bool,
    /// Whether the host may ask the code host for it. A row that sends
    /// nothing is lent no token.
    pub sends: bool,
}

const fn row(port: Port, method: &'static str) -> Row {
    Row {
        port,
        method,
        grant: false,
        sends: true,
    }
}

const fn unsent(port: Port, method: &'static str) -> Row {
    Row {
        port,
        method,
        grant: false,
        sends: false,
    }
}

const fn granted(port: Port, method: &'static str) -> Row {
    Row {
        port,
        method,
        grant: true,
        sends: true,
    }
}

/// The rows, port by port.
pub const ROWS: [Row; 33] = [
    // issue view, issue view --json comments, issue list --search
    row(Port::Blueprints, "blueprint"),
    row(Port::Blueprints, "comments"),
    row(Port::Blueprints, "search"),
    unsent(Port::Blueprints, "untold"),
    // issue view's labels, issue list, label list
    row(Port::Tickets, "ticket"),
    row(Port::Tickets, "recent"),
    row(Port::Tickets, "marks"),
    row(Port::Tickets, "label-names"),
    // issue list --search's url, repo view's url
    unsent(Port::Tickets, "link"),
    unsent(Port::Site, "read-page"),
    // issue create, issue edit, issue comment
    row(Port::BlueprintWrites, "open-blueprint"),
    row(Port::BlueprintWrites, "edit"),
    row(Port::BlueprintWrites, "comment"),
    // issue edit's labels, label create
    row(Port::TicketWrites, "mark"),
    row(Port::TicketWrites, "unmark"),
    row(Port::TicketWrites, "ensure-mark"),
    // pr view, pr list, pr diff, pr checks, repo view, api repos
    row(Port::CodeHost, "facts"),
    row(Port::CodeHost, "change"),
    row(Port::CodeHost, "changes"),
    row(Port::CodeHost, "reviews"),
    row(Port::CodeHost, "conversation"),
    row(Port::CodeHost, "checks"),
    row(Port::CodeHost, "diff"),
    row(Port::CodeHost, "merge-ways"),
    unsent(Port::CodeHost, "untold"),
    // pr create, pr edit, pr comment, pr ready, pr merge
    row(Port::CodeHostWrites, "open-change"),
    row(Port::CodeHostWrites, "edit-change"),
    row(Port::CodeHostWrites, "comment-change"),
    row(Port::CodeHostWrites, "set-draft"),
    granted(Port::CodeHostWrites, "merge-as"),
    // run list, run view
    row(Port::Runs, "recent"),
    row(Port::Runs, "run"),
    // the dated graphql exception's viewer
    row(Port::Identity, "me"),
];

/// The read port whose words a write port's handle answers too.
pub fn reads_of(port: Port) -> Option<Port> {
    match port {
        Port::TicketWrites => Some(Port::Tickets),
        Port::BlueprintWrites => Some(Port::Blueprints),
        Port::CodeHostWrites => Some(Port::CodeHost),
        _ => None,
    }
}

/// The row that admits `method` on `port`: its own, or, on a write port,
/// its read port's. None for every other pair.
pub fn row_of(port: Port, method: &str) -> Option<Row> {
    let on = |p: Port| {
        ROWS.iter()
            .find(|r| r.port == p && r.method == method)
            .copied()
    };
    on(port).or_else(|| reads_of(port).and_then(on))
}

/// Whether a stream's bytes come back with `method` of `port`: the diff
/// alone, of the methods on the list.
pub fn streams(port: Port, method: &str) -> bool {
    matches!(
        (port, method),
        (Port::CodeHost | Port::CodeHostWrites, "diff")
    )
}

#[cfg(test)]
mod tests;
