//! The calls the commands make: for each method its port, the arguments the
//! supervisor reads (`tehas_forge_supervise::args`) and the type of its
//! answer.

use std::num::NonZeroU32;

use serde::Serialize;
use tehas_adapter_api::sockets::Port;
use tehas_ports::{
    Account, Blueprint, BlueprintHit, BlueprintNo, Body, Bound, ChangeNo, Comment, CommentId,
    Depth, Marker, MarkerEdit, NewBlueprint, Posted, Revision, Took, WebLink, Whole, Within,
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
