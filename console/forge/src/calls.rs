//! The calls the commands make: for each method its port, the arguments the
//! supervisor reads (`tehas_forge_supervise::args`) and the type of its
//! answer.

use std::num::NonZeroU32;

use serde::Serialize;
use tehas_adapter_api::sockets::Port;
use tehas_ports::{
    Account, Blueprint, BlueprintHit, BlueprintNo, Body, Bound, ChangeNo, Cite, Comment, CommentId,
    Depth, Facts, Filter, MarkHeld, Marker, MarkerEdit, MergeWays, NewBlueprint, Posted, Ref,
    Revision, SitePage, Ticket, TicketDigest, TicketKey, Took, WebLink, Whole, Window, Within,
};

use crate::client::Ask;
use crate::words::Call;

/// A call that may not fit a frame, and why it does not.
pub type Made<T> = Result<Ask<T>, String>;

fn made<T>(port: Port, method: &'static str, no: Option<u64>, args: &impl Serialize) -> Made<T> {
    Ask::new(Call { port, method, no }, args)
}

/// Who the container is to the site.
pub fn me() -> Made<Account> {
    made(Port::Identity, "me", None, &())
}

/// One blueprint, with none of its comments.
pub fn blueprint(no: BlueprintNo) -> Made<Blueprint> {
    let args = (no, Depth::Cut { notes: 0 });
    made(Port::Blueprints, "blueprint", Some(no.get()), &args)
}

/// Every comment of a blueprint; past `bound` it is unread, never cut.
pub fn comments(no: BlueprintNo, bound: Bound) -> Made<Whole<Comment>> {
    let args = (no, bound);
    made(Port::Blueprints, "comments", Some(no.get()), &args)
}

/// The first `first` blueprints whose title or text has `words`.
pub fn search(words: &str, open: Option<bool>, first: NonZeroU32) -> Made<Took<BlueprintHit>> {
    let args = (words, Within::Everything, open, first);
    made(Port::Blueprints, "search", None, &args)
}

/// One ticket, with none of its history.
pub fn ticket(key: &TicketKey) -> Made<Ticket> {
    let no = match key {
        TicketKey::Number(n) => Some(n.get()),
        TicketKey::Key(_) => None,
    };
    let args = (key, Depth::Cut { notes: 0 }, None::<Window>);
    made(Port::Tickets, "ticket", no, &args)
}

/// The first `first` tickets, the one that changed last before the others.
pub fn recent(open: Option<bool>, first: NonZeroU32) -> Made<Took<TicketDigest>> {
    let filter = Filter {
        open,
        ..Filter::default()
    };
    made(Port::Tickets, "recent", None, &(filter, first))
}

/// Every mark the project has; past `bound` they are unread, never cut.
pub fn marks(bound: Bound) -> Made<Whole<MarkHeld>> {
    made(Port::Tickets, "marks", None, &(bound,))
}

/// Where a person opens a blueprint of this project, whether or not it is
/// there: nothing is asked of the code host. None where the site has no such
/// address.
pub fn link(no: BlueprintNo) -> Made<Option<WebLink>> {
    let args = (Cite::Blueprint(Ref::Here(no)),);
    made(Port::Tickets, "link", Some(no.get()), &args).map(Ask::bare)
}

/// Where a person opens the project, as [`link`] is asked and answered.
pub fn project_page() -> Made<Option<WebLink>> {
    let args = (SitePage::Project,);
    made(Port::Site, "read-page", None, &args).map(Ask::bare)
}

/// What the code host says of the project.
pub fn facts() -> Made<Facts> {
    made(Port::CodeHost, "facts", None, &())
}

/// The ways the project's settings let a change merge.
pub fn merge_ways() -> Made<MergeWays> {
    made(Port::CodeHost, "merge-ways", None, &())
}

pub fn open_blueprint(title: &str, body: String) -> Made<Posted<BlueprintNo>> {
    let new = NewBlueprint {
        title: title.to_string(),
        body: Body::Text(body),
        markers: Vec::new(),
    };
    made(Port::BlueprintWrites, "open-blueprint", None, &(new,))
}

/// A blueprint's new body. The supervisor reads the revision it edits at
/// itself and drops the one named here, so none is read for it.
pub fn edit(no: BlueprintNo, body: &str) -> Made<WebLink> {
    let args = (
        no,
        None::<&str>,
        Some(body),
        MarkerEdit::default(),
        Revision::new("the supervisor's"),
    );
    made(Port::BlueprintWrites, "edit", Some(no.get()), &args)
}

pub fn comment(no: BlueprintNo, body: &str) -> Made<Posted<CommentId>> {
    let args = (no, body, Vec::<Marker>::new());
    made(Port::BlueprintWrites, "comment", Some(no.get()), &args)
}

pub fn comment_change(no: ChangeNo, body: &str) -> Made<Posted<CommentId>> {
    let args = (no, body, Vec::<Marker>::new());
    made(
        Port::CodeHostWrites,
        "comment-change",
        Some(no.get()),
        &args,
    )
}
