//! A call's arguments read as the method's own types and written again
//! (`tehas_adapter_api::typed`), so what goes upstream is the supervisor's
//! encoding of a typed value, never the container's bytes: a member the
//! type does not name is gone, and one it names is read as the type reads
//! it or the call is refused.
//!
//! On the way the writes are held to text: a body is sent as its text and
//! never as a sum, a write carries no marker and an edit drops and sets
//! none, and a blueprint's edit is made at the revision the supervisor
//! reads itself, whatever revision the container names.

use std::num::NonZeroU32;

use serde::de::DeserializeOwned;
use serde::Serialize;
use tehas_adapter_api::frame::Item;
use tehas_adapter_api::sockets::Port;
use tehas_adapter_api::typed::{decode, encode};
use tehas_ports as p;

use crate::allow;

/// The arguments of a call as they go upstream.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Call {
    /// Sent as they stand.
    Args(Item),
    /// A blueprint's edit, sent once the supervisor has read the
    /// blueprint's revision ([`edit_at`]).
    EditAt {
        no: p::BlueprintNo,
        title: Option<String>,
        body: Option<String>,
    },
}

/// Why arguments are not sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unsent {
    /// They do not read as the method's types.
    Unread,
    /// A body given as a sum: a write takes the text.
    Summed,
    /// They name what is not an item or the page of this project.
    Outside,
    /// No row of the list names the method.
    Unlisted,
}

/// `args` read as `T` and written again.
fn again<T: Serialize + DeserializeOwned>(args: &Item) -> Result<Item, Unsent> {
    let typed: T = decode(args).map_err(|_| Unsent::Unread)?;
    encode(&typed).map_err(|_| Unsent::Unread)
}

/// `args` read as `T`, changed by `keep`, and written again.
fn kept<T: Serialize + DeserializeOwned>(
    args: &Item,
    keep: impl FnOnce(&mut T) -> Result<(), Unsent>,
) -> Result<Item, Unsent> {
    let mut typed: T = decode(args).map_err(|_| Unsent::Unread)?;
    keep(&mut typed)?;
    encode(&typed).map_err(|_| Unsent::Unread)
}

/// Text alone: a sum is refused.
fn text(body: &p::Body) -> Result<(), Unsent> {
    match body {
        p::Body::Text(_) => Ok(()),
        p::Body::Summed(_) => Err(Unsent::Summed),
    }
}

/// An item of this project by its number. Another project's, an account, a
/// marker and a mark have no address here, and nor has a ticket's key: its
/// text may spell another project's (`owner/name:7`).
fn own_item(what: &p::Cite) -> Result<(), Unsent> {
    match what {
        p::Cite::Ticket(p::Ref::Here(p::TicketKey::Number(_)))
        | p::Cite::Blueprint(p::Ref::Here(_))
        | p::Cite::Change(p::Ref::Here(_)) => Ok(()),
        _ => Err(Unsent::Outside),
    }
}

/// The project's own page, and no list of its tickets.
fn own_page(page: &p::SitePage) -> Result<(), Unsent> {
    match page {
        p::SitePage::Project => Ok(()),
        _ => Err(Unsent::Outside),
    }
}

/// The arguments of `method` of `port` as they go upstream.
pub fn retyped(port: Port, method: &str, args: &Item) -> Result<Call, Unsent> {
    let row = allow::row_of(port, method).ok_or(Unsent::Unlisted)?;
    let sent = match (row.port, row.method) {
        (Port::Blueprints, "blueprint") => again::<(p::BlueprintNo, p::Depth)>(args),
        (Port::Blueprints, "comments") => again::<(p::BlueprintNo, p::Bound)>(args),
        (Port::Blueprints, "search") => {
            again::<(String, p::Within, Option<bool>, NonZeroU32)>(args)
        }
        (Port::Tickets, "ticket") => again::<(p::TicketKey, p::Depth, Option<p::Window>)>(args),
        (Port::Tickets, "recent") => again::<(p::Filter, NonZeroU32)>(args),
        (Port::Tickets, "marks" | "label-names") => again::<(p::Bound,)>(args),
        (Port::Tickets, "link") => kept(args, |(what,): &mut (p::Cite,)| own_item(what)),
        (Port::Site, "read-page") => kept(args, |(page,): &mut (p::SitePage,)| own_page(page)),
        (Port::BlueprintWrites, "open-blueprint") => {
            kept(args, |(new,): &mut (p::NewBlueprint,)| {
                text(&new.body)?;
                new.markers.clear();
                Ok(())
            })
        }
        (Port::BlueprintWrites, "edit") => {
            type Edit = (
                p::BlueprintNo,
                Option<String>,
                Option<String>,
                p::MarkerEdit,
                p::Revision,
            );
            let (no, title, body, _, _): Edit = decode(args).map_err(|_| Unsent::Unread)?;
            return Ok(Call::EditAt { no, title, body });
        }
        (Port::BlueprintWrites, "comment") => kept(
            args,
            |(_, _, markers): &mut (p::BlueprintNo, String, Vec<p::Marker>)| {
                markers.clear();
                Ok(())
            },
        ),
        (Port::TicketWrites, "mark" | "unmark") => again::<(p::TicketKey, p::Mark)>(args),
        (Port::TicketWrites, "ensure-mark") => again::<(p::MarkSpec,)>(args),
        (Port::CodeHost, "facts" | "merge-ways" | "untold")
        | (Port::Blueprints, "untold")
        | (Port::Identity, "me") => again::<()>(args),
        (Port::CodeHost, "change" | "reviews" | "conversation") => {
            again::<(p::ChangeNo, p::Bound)>(args)
        }
        (Port::CodeHost, "changes") => again::<(p::ChangeFilter, p::Bound)>(args),
        (Port::CodeHost, "checks") => again::<(p::CommitId, Option<String>)>(args),
        (Port::CodeHost, "diff") => again::<(p::ChangeNo, u64)>(args),
        (Port::CodeHostWrites, "propose") => kept(args, |(proposal,): &mut (p::Proposal,)| {
            text(&proposal.change.body)
        }),
        (Port::CodeHostWrites, "open-change") => {
            kept(args, |(new,): &mut (p::NewChange,)| text(&new.body))
        }
        (Port::CodeHostWrites, "edit-change") => kept(
            args,
            |(_, _, _, markers): &mut (
                p::ChangeNo,
                Option<String>,
                Option<String>,
                p::MarkerEdit,
            )| {
                *markers = p::MarkerEdit::default();
                Ok(())
            },
        ),
        (Port::CodeHostWrites, "comment-change") => kept(
            args,
            |(_, _, markers): &mut (p::ChangeNo, String, Vec<p::Marker>)| {
                markers.clear();
                Ok(())
            },
        ),
        (Port::CodeHostWrites, "set-draft") => again::<(p::ChangeNo, bool)>(args),
        (Port::CodeHostWrites, "merge") => again::<(p::ChangeNo, p::CommitId, p::MergeHow)>(args),
        (Port::CodeHostWrites, "merge-as") => again::<(
            p::ChangeNo,
            p::CommitId,
            p::Branch,
            p::MergeHow,
            Option<String>,
            bool,
        )>(args),
        (Port::Runs, "recent") => again::<(p::RunFilter, NonZeroU32)>(args),
        (Port::Runs, "run") => again::<(p::RunId,)>(args),
        _ => Err(Unsent::Unlisted),
    };
    sent.map(Call::Args)
}

/// The arguments of the blueprint read an edit is made after: the
/// blueprint, with no comment.
pub fn revision_read(no: p::BlueprintNo) -> Result<Item, Unsent> {
    encode(&(no, p::Depth::Cut { notes: 0 })).map_err(|_| Unsent::Unread)
}

/// The arguments of a blueprint's edit at `since`, the revision the
/// supervisor read: no marker set or dropped.
pub fn edit_at(
    no: p::BlueprintNo,
    title: Option<&str>,
    body: Option<&str>,
    since: &p::Revision,
) -> Result<Item, Unsent> {
    encode(&(no, title, body, p::MarkerEdit::default(), since)).map_err(|_| Unsent::Unread)
}

/// The revision a blueprint read answered, or the outcome the read ended
/// with: a read that failed is never told as an issue that is not there.
pub fn revision_of(answer: &Item) -> p::Got<p::Revision> {
    let read: p::Got<p::Blueprint> =
        decode(answer).map_err(|_| p::Outcome::Unread(p::Unread::Malformed))?;
    read.map(|b| b.revision)
}

#[cfg(test)]
mod tests;
