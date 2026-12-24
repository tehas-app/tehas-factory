//! The site of a read-only instance: its reads are the site's own, and each
//! write handle says what it would have sent and sends nothing.
//!
//! A held handle keeps a read handle and no other, so it has nothing to
//! write with, and a write method added to a port does not compile until it
//! is answered here.

use super::{on_in, would};
use std::num::{NonZeroU32, NonZeroU64};
use std::path::PathBuf;
use std::sync::Arc;
use tehas_ports::*;

/// `site` as the instance of these settings may use it: the site itself, or
/// on a read-only instance the site with its writes held.
pub fn held_site(settings: &dyn Fn(&str) -> Option<String>, site: Box<dyn Site>) -> Box<dyn Site> {
    if on_in(settings) {
        Box::new(Held(Arc::from(site), home_of(settings)))
    } else {
        site
    }
}

/// [`held_site`], for a caller that is given one ticket write handle.
pub fn held_ticket_writes(
    settings: &dyn Fn(&str) -> Option<String>,
    handle: Box<dyn TicketWrites + Send>,
) -> Box<dyn TicketWrites + Send> {
    if on_in(settings) {
        Box::new(Reads::<dyn Tickets + Send>(handle, home_of(settings)))
    } else {
        handle
    }
}

/// The home whose log keeps the lines.
fn home_of(settings: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    settings("TEHAS_HOME")
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
}

struct Held(Arc<dyn Site>, Option<PathBuf>);

/// A port's read handle in the place of its write handle.
struct Reads<H: ?Sized>(Box<H>, Option<PathBuf>);

/// Methods handed to the inner handle or site as they are.
macro_rules! pass {
    ($(fn $name:ident(&mut self $(, $a:ident: $t:ty)* $(,)?) -> $r:ty;)*) => {
        $(fn $name(&mut self $(, $a: $t)*) -> $r { self.0.$name($($a),*) })*
    };
    ($(fn $name:ident(&self $(, $a:ident: $t:ty)* $(,)?) -> $r:ty;)*) => {
        $(fn $name(&self $(, $a: $t)*) -> $r { self.0.$name($($a),*) })*
    };
}

impl Site for Held {
    fn ticket_writes(&self, by: &Actor, caller: Caller) -> Got<Box<dyn TicketWrites + Send>> {
        Ok(Box::new(Reads(self.0.tickets(by, caller)?, self.1.clone())))
    }
    fn blueprint_writes(&self, by: &Actor, caller: Caller) -> Got<Box<dyn BlueprintWrites + Send>> {
        Ok(Box::new(Reads(
            self.0.blueprints(by, caller)?,
            self.1.clone(),
        )))
    }
    fn code_host_writes(&self, by: &Actor, caller: Caller) -> Got<Box<dyn CodeHostWrites + Send>> {
        Ok(Box::new(Reads(
            self.0.code_host(by, caller)?,
            self.1.clone(),
        )))
    }
    fn until(&self, until: At) -> Arc<dyn Site> {
        Arc::new(Held(self.0.until(until), self.1.clone()))
    }
    fn configure_instance(&self, words: &InstanceWords) {
        self.0.configure_instance(words);
    }
    pass! {
        fn realms(&self) -> &[Realm];
        fn tickets(&self, by: &Actor, caller: Caller) -> Got<Box<dyn Tickets + Send>>;
        fn blueprints(&self, by: &Actor, caller: Caller) -> Got<Box<dyn Blueprints + Send>>;
        fn code_host(&self, by: &Actor, caller: Caller) -> Got<Box<dyn CodeHost + Send>>;
        fn identity(&self, by: &Actor, caller: Caller) -> Got<Box<dyn Identity + Send>>;
        fn board(&self, by: &Actor, caller: Caller) -> Got<Box<dyn Board + Send>>;
        fn runs(&self, by: &Actor, caller: Caller) -> Got<Box<dyn Runs + Send>>;
        fn meter(&self) -> Vec<MeterRow>;
        fn mark_name(&self, mark: &Mark) -> String;
        fn marker_text(&self, marker: &Marker) -> String;
        fn names_in(&self, text: &str) -> Vec<Named>;
        fn read_names(&self, text: &str) -> Got<Vec<Named>>;
        fn project_of(&self, remote: &GitRemote) -> Option<ProjectName>;
        fn page(&self, page: &SitePage) -> Option<WebLink>;
        fn read_page(&self, page: &SitePage) -> Got<Option<WebLink>>;
        fn holds_marker(&self, text: &str) -> bool;
        fn commit_email(&self, who: &Account) -> Option<String>;
    }
}

impl<H: Reports + ?Sized> Reports for Reads<H> {
    pass! {
        fn take_reports(&mut self) -> Got<Vec<Report>>;
    }
}

impl<H: Cites + ?Sized> Cites for Reads<H> {
    pass! {
        fn cite(&self, what: &Cite) -> String;
        fn link(&self, what: &Cite) -> Option<WebLink>;
    }
}

impl Tickets for Reads<dyn Tickets + Send> {
    pass! {
        fn ticket(&mut self, key: &TicketKey, depth: Depth, history: Option<Window>) -> Got<Ticket>;
        fn what_is(&mut self, number: NonZeroU64) -> Got<Item>;
        fn what_are(&mut self, numbers: &[NonZeroU64]) -> Vec<(NonZeroU64, Got<Item>)>;
        fn list(&mut self, filter: &Filter, bound: Bound) -> Got<Whole<TicketDigest>>;
        fn recent(&mut self, filter: &Filter, first: NonZeroU32) -> Got<Took<TicketDigest>>;
        fn count(&mut self, filter: &Filter) -> Got<u64>;
        fn several(&mut self, keys: &[TicketKey]) -> Vec<(TicketKey, Got<TicketDigest>)>;
        fn several_with_closers(&mut self, keys: &[TicketKey]) -> Vec<(TicketKey, Got<WithCloser>)>;
        fn history(
            &mut self,
            key: &TicketKey,
            window: Window,
            only: Option<&[HappenedKind]>,
        ) -> Got<Took<TicketEvent>>;
        fn notes(&mut self, key: &TicketKey, window: Window) -> Got<Took<Comment>>;
        fn note_edits(&mut self, id: &CommentId, bound: Bound) -> Got<Whole<Edit>>;
        fn blockers(&mut self, key: &TicketKey) -> Got<Whole<Blocker>>;
        fn parts(&mut self, key: &TicketKey) -> Got<Whole<Part>>;
        fn closed_since(
            &mut self,
            filter: &Filter,
            since: At,
            bound: Bound,
        ) -> Got<Whole<ClosedTicket>>;
        fn search(
            &mut self,
            words: &str,
            within: Within,
            open: Option<bool>,
            first: NonZeroU32,
        ) -> Got<Took<TicketDigest>>;
        fn filed_by(&mut self, by: &AccountId, since: At, bound: Bound) -> Got<Whole<Filed>>;
        fn find_marked(
            &mut self,
            mark: &Mark,
            kind: &MarkerKind,
            key: &MarkerKey,
            open: Option<bool>,
        ) -> Got<Whole<TicketKey>>;
        fn kinds(&mut self) -> Got<Whole<Kind>>;
        fn marks(&mut self, bound: Bound) -> Got<Whole<MarkHeld>>;
        fn targets(&mut self, bound: Bound) -> Got<Whole<Target>>;
        fn delta(&mut self, from: Option<&Cursor>, bound: Bound) -> Got<TicketDelta>;
        fn parts_since(&mut self, keys: &[TicketKey]) -> Vec<(TicketKey, Got<PartSince>)>;
        fn label_names(&mut self, bound: Bound) -> Got<LabelNames>;
    }
    pass! {
        fn new_ticket_link(&self, title: &str, text: &str) -> WebLink;
    }
}

impl Blueprints for Reads<dyn Blueprints + Send> {
    pass! {
        fn blueprint(&mut self, no: BlueprintNo, depth: Depth) -> Got<Blueprint>;
        fn several(
            &mut self,
            nos: &[BlueprintNo],
            depth: Depth,
        ) -> Vec<(BlueprintNo, Got<Blueprint>)>;
        fn comments(&mut self, no: BlueprintNo, bound: Bound) -> Got<Whole<Comment>>;
        fn comments_by_id(&mut self, ids: &[CommentId]) -> Vec<(CommentId, Got<Comment>)>;
        fn body_edits(&mut self, no: BlueprintNo, bound: Bound) -> Got<Whole<Edit>>;
        fn body_edits_of(
            &mut self,
            nos: &[BlueprintNo],
            bound: Bound,
        ) -> Vec<(BlueprintNo, Got<Whole<Edit>>)>;
        fn body_edits_together(
            &mut self,
            nos: &[BlueprintNo],
            bound: Bound,
        ) -> Got<Vec<(BlueprintNo, Got<Whole<Edit>>)>>;
        fn search(
            &mut self,
            words: &str,
            within: Within,
            open: Option<bool>,
            first: NonZeroU32,
        ) -> Got<Took<BlueprintHit>>;
        fn attachments(&mut self, no: BlueprintNo) -> Got<Whole<Attachment>>;
        fn fetch(&mut self, a: &AttachmentId, limit: u64, into: &mut dyn std::io::Write) -> Did;
        fn delta(&mut self, from: Option<&Cursor>, bound: Bound) -> Got<BlueprintDelta>;
    }
    pass! {
        fn attachments_in(&self, text: &str) -> Got<Vec<Attachment>>;
        fn untold(&self) -> Vec<Untold>;
    }
}

impl CodeHost for Reads<dyn CodeHost + Send> {
    pass! {
        fn facts(&mut self) -> Got<Facts>;
        fn branch(&mut self, name: &Branch) -> Got<Option<CommitId>>;
        fn file(&mut self, path: &RepoPath, at: &Rev, limit: u64) -> Got<Vec<u8>>;
        fn changes(&mut self, filter: &ChangeFilter, bound: Bound) -> Got<Whole<ChangeDigest>>;
        fn change(&mut self, no: ChangeNo, bound: Bound) -> Got<Change>;
        fn changed_files(&mut self, no: ChangeNo, bound: Bound) -> Got<Whole<ChangedFile>>;
        fn activity(&mut self, no: ChangeNo, window: Window) -> Got<Took<ChangeEvent>>;
        fn reviews(&mut self, no: ChangeNo, bound: Bound) -> Got<Whole<ChangeReview>>;
        fn review_comments(&mut self, no: ChangeNo, bound: Bound) -> Got<Whole<ReviewComment>>;
        fn conversation(&mut self, no: ChangeNo, bound: Bound) -> Got<Whole<Comment>>;
        fn may_write(&mut self, who: &Login) -> Got<bool>;
        fn checks(&mut self, at: &CommitId, name: Option<&str>) -> Got<Checks>;
        fn branch_checks(
            &mut self,
            branch: &Branch,
            name: Option<&str>,
        ) -> Got<Option<(CommitId, Checks)>>;
        fn tags(&mut self, bound: Bound) -> Got<Whole<Tag>>;
        fn recent_tags(&mut self, first: NonZeroU32) -> Got<Took<Tag>>;
        fn resolve_tag(&mut self, name: &TagName) -> Got<CommitId>;
        fn releases(&mut self, bound: Bound) -> Got<Whole<Release>>;
        fn recent_releases(&mut self, first: NonZeroU32) -> Got<Took<Release>>;
        fn latest_release(&mut self) -> Got<Option<Release>>;
        fn release(&mut self, tag: &TagName) -> Got<Release>;
        fn download(
            &mut self,
            tag: &TagName,
            file: &FileName,
            limit: u64,
            into: &mut dyn std::io::Write,
        ) -> Did;
        fn archive(&mut self, at: &CommitId, limit: u64, into: &mut dyn std::io::Write) -> Did;
        fn delta(&mut self, from: Option<&Cursor>, bound: Bound) -> Got<ChangeDelta>;
        fn remote(&mut self, access: Access) -> Got<Remote>;
        fn diff(&mut self, no: ChangeNo, limit: u64, into: &mut dyn std::io::Write) -> Did;
        fn merge_ways(&mut self) -> Got<MergeWays>;
    }
    pass! {
        fn untold(&self) -> Vec<Untold>;
    }
}

/// Write methods, each answered by [`would`] as the write of that kind.
macro_rules! hold {
    ($(fn $name:ident($($t:ty),*) -> $r:ty = $kind:ident;)*) => {
        $(fn $name(&mut self $(, _: $t)*) -> $r { Err(would(self.1.as_deref(), WriteKind::$kind)) })*
    };
}

impl TicketWrites for Reads<dyn Tickets + Send> {
    fn apply(
        &mut self,
        _: &TicketKey,
        step: &Step,
    ) -> (Applied<StepPart>, Option<Posted<CommentId>>) {
        let note = step.note.is_some() || !step.markers.is_empty();
        let unmark = step.unmark.iter().cloned().map(StepPart::Unmark);
        let mark = step.mark.iter().cloned().map(StepPart::Mark);
        let parts = note
            .then_some(StepPart::Note)
            .into_iter()
            .chain(unmark)
            .chain(mark)
            .chain(step.close.as_ref().map(|_| StepPart::Close));
        let mut applied = Applied::default();
        for part in parts {
            let kind = match part {
                StepPart::Note => WriteKind::TicketNote,
                StepPart::Unmark(_) => WriteKind::Unmark,
                StepPart::Mark(_) => WriteKind::Mark,
                StepPart::Close => WriteKind::Close,
            };
            let why = would(self.1.as_deref(), kind);
            applied.stopped.get_or_insert((part, why));
        }
        (applied, None)
    }
    fn prepare(&mut self) -> Result<(), Unprepared> {
        Err(would(self.1.as_deref(), WriteKind::Prepare).into())
    }
    hold! {
        fn prepare_one(&Mark) -> Did = Prepare;
        fn ensure_mark(&MarkSpec) -> Did = EnsureMark;
        fn mark(&TicketKey, &Mark) -> Did = Mark;
        fn unmark(&TicketKey, &Mark) -> Did = Unmark;
        fn close(&TicketKey, &CloseReason) -> Did = Close;
        fn note(&TicketKey, &str, &[Marker]) -> Got<Posted<CommentId>> = TicketNote;
        fn file(&NewTicket) -> Got<Posted<TicketKey>> = FileTicket;
        fn edit(&TicketKey, Option<&str>, Option<&str>, &MarkerEdit, &Revision) -> Got<WebLink> = EditTicket;
        fn set_kind(&TicketKey, Option<&Kind>) -> Did = SetKind;
        fn wait_on(&TicketKey, &Item) -> Did = WaitOn;
        fn stop_waiting(&TicketKey, &Item) -> Did = StopWaiting;
        fn assign(&TicketKey, &AccountId) -> Did = Assign;
        fn add_part(&TicketKey, &TicketKey) -> Did = AddPart;
        fn new_target(&str, Option<At>) -> Got<TargetId> = NewTarget;
        fn edit_target(&TargetId, &TargetEdit) -> Did = EditTarget;
        fn set_target(&TicketKey, Option<&TargetId>) -> Did = SetTarget;
    }
}

impl BlueprintWrites for Reads<dyn Blueprints + Send> {
    hold! {
        fn open(&NewBlueprint) -> Got<Posted<BlueprintNo>> = OpenBlueprint;
        fn edit(BlueprintNo, Option<&str>, Option<&str>, &MarkerEdit, &Revision) -> Got<WebLink> = EditBlueprint;
        fn comment(BlueprintNo, &str, &[Marker]) -> Got<Posted<CommentId>> = Comment;
        fn edit_comment(&CommentId, &str, &MarkerEdit, &Revision) -> Got<WebLink> = EditComment;
    }
}

impl CodeHostWrites for Reads<dyn CodeHost + Send> {
    fn propose(&mut self, _: &Proposal, _: &dyn Blobs) -> Result<Proposed, Applied<ProposalPart>> {
        let mut applied = Applied::default();
        let why = would(self.1.as_deref(), WriteKind::Propose);
        applied.stopped = Some((ProposalPart::Branch, why));
        Err(applied)
    }
    hold! {
        fn open_change(&NewChange) -> Got<Posted<ChangeNo>> = OpenChange;
        fn edit_change(ChangeNo, Option<&str>, Option<&str>, &MarkerEdit) -> Got<WebLink> = EditChange;
        fn mark_change(ChangeNo, &Mark) -> Did = MarkChange;
        fn unmark_change(ChangeNo, &Mark) -> Did = UnmarkChange;
        fn comment_change(ChangeNo, &str, &[Marker]) -> Got<Posted<CommentId>> = CommentChange;
        fn close_change(ChangeNo) -> Did = CloseChange;
        fn merge(ChangeNo, &CommitId, MergeHow) -> Did = Merge;
        fn tag(&TagName, &CommitId) -> Did = Tag;
        fn set_draft(ChangeNo, bool) -> Did = SetDraft;
        fn merge_as(ChangeNo, &CommitId, &Branch, MergeHow, Option<&str>, bool) -> Got<Option<Branch>> = MergeAs;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_ports::fake::{FakeSite, World};

    const C: Caller = Caller::new("test.read-only");

    fn held(w: &World) -> Box<dyn Site> {
        let settings = |name: &str| (name == super::super::NAME).then(|| "1".to_string());
        held_site(&settings, Box::new(FakeSite::new(w)))
    }

    #[test]
    fn a_read_only_site_holds_set_draft_and_merge_as_and_passes_their_reads() {
        let w = World::new().change(50, "work", |c| c.title("work"));
        w.put_file("work", "notes.txt", b"words");
        let head = w.head("work").unwrap();
        let no = ChangeNo::new(50).unwrap();
        let mut h = held(&w)
            .code_host_writes(&Actor::Ours(Scope::Full), C)
            .unwrap();
        let (sent, wrote) = (w.sent(), w.wrote().len());
        let held = Err(Outcome::Refused(Refusal::ReadOnly));
        assert_eq!(h.set_draft(no, true), held);
        assert_eq!(
            h.merge_as(
                no,
                &head,
                &Branch::new("main").unwrap(),
                MergeHow::Squash,
                Some("subject"),
                true
            ),
            Err(Outcome::Refused(Refusal::ReadOnly))
        );
        assert_eq!(w.sent(), sent);
        assert_eq!(w.wrote().len(), wrote);
        let c = h.change(no, ALL_MAX).unwrap().digest;
        assert!(!c.draft);
        assert_eq!(c.state, ChangeState::Open);
        assert_eq!(w.head("work"), Some(head));
        let mut diff = Vec::new();
        h.diff(no, 1 << 10, &mut diff).unwrap();
        assert!(diff.starts_with(b"+++ notes.txt\n"), "{diff:?}");
        assert!(h.merge_ways().unwrap().squash);
    }

    #[test]
    fn a_read_only_site_passes_the_reads_of_the_minor() {
        let w = World::same_item()
            .ticket(1, |t| t.title("one"))
            .untold(&[Untold::Closes])
            .person("p", "alice");
        let site = held(&w);
        let mut t = site.ticket_writes(&Actor::Ours(Scope::Full), C).unwrap();
        assert!(t.parts_since(&[w.key(1)])[0].1.is_ok());
        assert!(t.label_names(ALL_MAX).is_ok());
        let person = Actor::Person(PersonKey::new("p"));
        let b = site.blueprint_writes(&person, C).unwrap();
        let c = site.code_host_writes(&person, C).unwrap();
        assert_eq!(b.untold(), [Untold::Closes]);
        assert_eq!(c.untold(), [Untold::Closes]);
    }

    #[test]
    fn a_read_only_site_passes_the_runs() {
        let mut run = Run::new(
            RunId::new(7).unwrap(),
            CheckStatus::Running,
            CommitId::new("c".repeat(40)).unwrap(),
        );
        run.workflow = "ci".into();
        let w = World::new().workflow_run(run.clone());
        let mut h = held(&w).runs(&Actor::Ours(Scope::Read), C).unwrap();
        let page = h
            .recent(&RunFilter::default(), std::num::NonZeroU32::MIN)
            .unwrap();
        assert_eq!(page.items, [run.clone()]);
        assert_eq!(h.run(run.id), Ok(run));
        assert!(w.wrote().is_empty());
    }
}
