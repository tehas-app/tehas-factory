//! The calls the commands make: for each method its port, the arguments the
//! supervisor reads (`tehas_forge_supervise::args`) and the type of its
//! answer.

use std::num::NonZeroU32;

use serde::Serialize;
use tehas_adapter_api::sockets::Port;
use tehas_ports::{
    Account, Blueprint, BlueprintHit, BlueprintNo, Body, Bound, Branch, Change, ChangeDigest,
    ChangeFilter, ChangeNo, ChangeReview, Checks, Cite, Comment, CommentId, CommitId, Depth, Facts,
    Filter, LabelNames, Mark, MarkHeld, MarkSpec, Marker, MarkerEdit, MergeHow, MergeWays,
    NewBlueprint, NewChange, Posted, Ref, Revision, Run, RunFilter, RunId, SitePage, Ticket,
    TicketDigest, TicketKey, Took, WebLink, Whole, Window, Within,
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

/// The first `first` tickets that carry every mark of `carrying`, as
/// [`recent`] gives them: the marks narrow the list before the first are
/// taken, so the limit counts only the tickets that carry them.
pub fn recent_carrying(
    open: Option<bool>,
    carrying: Vec<Mark>,
    first: NonZeroU32,
) -> Made<Took<TicketDigest>> {
    let filter = Filter {
        open,
        carrying,
        ..Filter::default()
    };
    made(Port::Tickets, "recent", None, &(filter, first))
}

/// Every mark the project has; past `bound` they are unread, never cut.
pub fn marks(bound: Bound) -> Made<Whole<MarkHeld>> {
    made(Port::Tickets, "marks", None, &(bound,))
}

/// The names of the project's labels, and what they leave out; past `bound`
/// they are unread, never cut.
pub fn label_names(bound: Bound) -> Made<LabelNames> {
    made(Port::Tickets, "label-names", None, &(bound,))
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

/// The changes `filter` takes, all of them; past `bound` they are unread,
/// never cut.
pub fn changes(filter: &ChangeFilter, bound: Bound) -> Made<Whole<ChangeDigest>> {
    let no = match filter.numbers[..] {
        [no] => Some(no.get()),
        _ => None,
    };
    made(Port::CodeHost, "changes", no, &(filter, bound))
}

/// Puts `mark` on a ticket, or takes it off.
pub fn set_mark(key: &TicketKey, mark: &Mark, on: bool) -> Made<()> {
    let no = match key {
        TicketKey::Number(n) => Some(n.get()),
        TicketKey::Key(_) => None,
    };
    let args = (key, mark);
    if on {
        made(Port::TicketWrites, "mark", no, &args)
    } else {
        made(Port::TicketWrites, "unmark", no, &args)
    }
}

/// Makes a mark of the project's own, or gives one that is there the colour
/// and the text of `spec`.
pub fn ensure_mark(spec: &MarkSpec) -> Made<()> {
    made(Port::TicketWrites, "ensure-mark", None, &(spec,))
}

/// One change with its files, reviews and comments, each whole.
pub fn change(no: ChangeNo, bound: Bound) -> Made<Change> {
    made(Port::CodeHost, "change", Some(no.get()), &(no, bound))
}

/// What each reviewer of a change said, in the order of its reviews.
pub fn reviews(no: ChangeNo, bound: Bound) -> Made<Whole<ChangeReview>> {
    made(Port::CodeHost, "reviews", Some(no.get()), &(no, bound))
}

pub fn conversation(no: ChangeNo, bound: Bound) -> Made<Whole<Comment>> {
    made(Port::CodeHost, "conversation", Some(no.get()), &(no, bound))
}

/// Every check of the commit `at`.
pub fn checks(at: &CommitId) -> Made<Checks> {
    made(Port::CodeHost, "checks", None, &(at, None::<String>))
}

/// The newest `first` runs that `filter` takes.
pub fn runs(filter: &RunFilter, first: NonZeroU32) -> Made<Took<Run>> {
    made(Port::Runs, "recent", None, &(filter, first))
}

pub fn run(id: RunId) -> Made<Run> {
    made(Port::Runs, "run", Some(id.get()), &(id,))
}

/// The diff of a change, as a stream of at most `most` bytes.
pub fn diff(no: ChangeNo, most: u64) -> Made<()> {
    made(Port::CodeHost, "diff", Some(no.get()), &(no, most))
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

/// Opens the change `new`.
pub fn open_change(new: &NewChange) -> Made<Posted<ChangeNo>> {
    made(Port::CodeHostWrites, "open-change", None, &(new,))
}

/// Gives a change the text `body`; its title stays.
pub fn edit_change(no: ChangeNo, body: &str) -> Made<WebLink> {
    let args = (no, None::<&str>, Some(body), MarkerEdit::default());
    made(Port::CodeHostWrites, "edit-change", Some(no.get()), &args)
}

/// Merges a change at `head` into `base`. The answer is its branch where that
/// was to be deleted and may still stand.
pub fn merge_as(
    no: ChangeNo,
    head: &CommitId,
    base: &Branch,
    how: MergeHow,
    subject: Option<&str>,
    drop_head: bool,
) -> Made<Option<Branch>> {
    let args = (no, head, base, how, subject, drop_head);
    made(Port::CodeHostWrites, "merge-as", Some(no.get()), &args)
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
