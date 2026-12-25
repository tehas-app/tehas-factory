//! The handles of the operator's site, each call they make counted for the
//! poll's cost. The count is the poll's own, so a link that reconnects, and
//! with it the host's meter, does not lose calls.

use std::num::{NonZeroU32, NonZeroU64};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tehas_ports::*;

/// A handle that adds one to `calls` for each call it passes on.
struct Counted<T: ?Sized> {
    inner: Box<T>,
    calls: Arc<AtomicU64>,
}

fn count<T: ?Sized>(inner: Box<T>, calls: &Arc<AtomicU64>) -> Counted<T> {
    let calls = calls.clone();
    Counted { inner, calls }
}

/// `h`'s handles, counted into `calls`.
pub fn handles(h: crate::apply::Handles, calls: &Arc<AtomicU64>) -> crate::apply::Handles {
    crate::apply::Handles {
        writes: Box::new(count(h.writes, calls)),
        tickets: Box::new(count(h.tickets, calls)),
        blueprints: Box::new(count(h.blueprints, calls)),
        code_host: Box::new(count(h.code_host, calls)),
        board: Box::new(count(h.board, calls)),
    }
}

/// `b`, counted into `calls`.
pub fn board(b: Box<dyn Board + Send>, calls: &Arc<AtomicU64>) -> Box<dyn Board + Send> {
    Box::new(count(b, calls))
}

/// `i`, counted into `calls`.
pub fn identity(i: Box<dyn Identity + Send>, calls: &Arc<AtomicU64>) -> Box<dyn Identity + Send> {
    Box::new(count(i, calls))
}

macro_rules! pass {
    ($($m:ident($($a:ident: $t:ty),*) -> $r:ty;)*) => {$(
        fn $m(&mut self, $($a: $t),*) -> $r {
            self.calls.fetch_add(1, Ordering::Relaxed);
            self.inner.$m($($a),*)
        }
    )*};
}

impl<T: ?Sized + Reports> Reports for Counted<T> {
    fn take_reports(&mut self) -> Got<Vec<Report>> {
        self.inner.take_reports()
    }
}

impl<T: ?Sized + Cites> Cites for Counted<T> {
    fn cite(&self, what: &Cite) -> String {
        self.inner.cite(what)
    }
    fn link(&self, what: &Cite) -> Option<WebLink> {
        self.inner.link(what)
    }
}

impl<T: ?Sized + Writes> Writes for Counted<T> {
    pass!(send(w: &Write, files: &dyn Blobs) -> Got<Receipt>;);
    fn read_only(&self) -> bool {
        self.inner.read_only()
    }
}

impl<T: ?Sized + Tickets> Tickets for Counted<T> {
    pass!(
        ticket(key: &TicketKey, depth: Depth, history: Option<Window>) -> Got<Ticket>;
        what_is(number: NonZeroU64) -> Got<Item>;
        what_are(numbers: &[NonZeroU64]) -> Vec<(NonZeroU64, Got<Item>)>;
        list(filter: &Filter, bound: Bound) -> Got<Whole<TicketDigest>>;
        recent(filter: &Filter, first: NonZeroU32) -> Got<Took<TicketDigest>>;
        count(filter: &Filter) -> Got<u64>;
        several(keys: &[TicketKey]) -> Vec<(TicketKey, Got<TicketDigest>)>;
        several_with_closers(keys: &[TicketKey]) -> Vec<(TicketKey, Got<WithCloser>)>;
        history(key: &TicketKey, window: Window, only: Option<&[HappenedKind]>) -> Got<Took<TicketEvent>>;
        notes(key: &TicketKey, window: Window) -> Got<Took<Comment>>;
        note_edits(id: &CommentId, bound: Bound) -> Got<Whole<Edit>>;
        blockers(key: &TicketKey) -> Got<Whole<Blocker>>;
        parts(key: &TicketKey) -> Got<Whole<Part>>;
        closed_since(filter: &Filter, since: At, bound: Bound) -> Got<Whole<ClosedTicket>>;
        search(words: &str, within: Within, open: Option<bool>, first: NonZeroU32) -> Got<Took<TicketDigest>>;
        filed_by(by: &AccountId, since: At, bound: Bound) -> Got<Whole<Filed>>;
        find_marked(mark: &Mark, kind: &MarkerKind, key: &MarkerKey, open: Option<bool>) -> Got<Whole<TicketKey>>;
        kinds() -> Got<Whole<Kind>>;
        marks(bound: Bound) -> Got<Whole<MarkHeld>>;
        targets(bound: Bound) -> Got<Whole<Target>>;
        delta(from: Option<&Cursor>, bound: Bound) -> Got<TicketDelta>;
        parts_since(keys: &[TicketKey]) -> Vec<(TicketKey, Got<PartSince>)>;
        label_names(bound: Bound) -> Got<LabelNames>;
    );
    fn new_ticket_link(&self, title: &str, text: &str) -> WebLink {
        self.inner.new_ticket_link(title, text)
    }
}

impl<T: ?Sized + Blueprints> Blueprints for Counted<T> {
    pass!(
        blueprint(no: BlueprintNo, depth: Depth) -> Got<Blueprint>;
        several(nos: &[BlueprintNo], depth: Depth) -> Vec<(BlueprintNo, Got<Blueprint>)>;
        comments(no: BlueprintNo, bound: Bound) -> Got<Whole<Comment>>;
        comments_by_id(ids: &[CommentId]) -> Vec<(CommentId, Got<Comment>)>;
        body_edits(no: BlueprintNo, bound: Bound) -> Got<Whole<Edit>>;
        body_edits_of(nos: &[BlueprintNo], bound: Bound) -> Vec<(BlueprintNo, Got<Whole<Edit>>)>;
        body_edits_together(nos: &[BlueprintNo], bound: Bound) -> Got<Vec<(BlueprintNo, Got<Whole<Edit>>)>>;
        search(words: &str, within: Within, open: Option<bool>, first: NonZeroU32) -> Got<Took<BlueprintHit>>;
        attachments(no: BlueprintNo) -> Got<Whole<Attachment>>;
        fetch(a: &AttachmentId, limit: u64, into: &mut dyn std::io::Write) -> Did;
        delta(from: Option<&Cursor>, bound: Bound) -> Got<BlueprintDelta>;
    );
    fn attachments_in(&self, text: &str) -> Got<Vec<Attachment>> {
        self.inner.attachments_in(text)
    }
    fn untold(&self) -> Vec<Untold> {
        self.inner.untold()
    }
}

impl<T: ?Sized + CodeHost> CodeHost for Counted<T> {
    pass!(
        facts() -> Got<Facts>;
        branch(name: &Branch) -> Got<Option<CommitId>>;
        file(path: &RepoPath, at: &Rev, limit: u64) -> Got<Vec<u8>>;
        changes(filter: &ChangeFilter, bound: Bound) -> Got<Whole<ChangeDigest>>;
        change(no: ChangeNo, bound: Bound) -> Got<Change>;
        changed_files(no: ChangeNo, bound: Bound) -> Got<Whole<ChangedFile>>;
        activity(no: ChangeNo, window: Window) -> Got<Took<ChangeEvent>>;
        reviews(no: ChangeNo, bound: Bound) -> Got<Whole<ChangeReview>>;
        review_comments(no: ChangeNo, bound: Bound) -> Got<Whole<ReviewComment>>;
        conversation(no: ChangeNo, bound: Bound) -> Got<Whole<Comment>>;
        may_write(who: &Login) -> Got<bool>;
        checks(at: &CommitId, name: Option<&str>) -> Got<Checks>;
        branch_checks(branch: &Branch, name: Option<&str>) -> Got<Option<(CommitId, Checks)>>;
        tags(bound: Bound) -> Got<Whole<Tag>>;
        recent_tags(first: NonZeroU32) -> Got<Took<Tag>>;
        resolve_tag(name: &TagName) -> Got<CommitId>;
        releases(bound: Bound) -> Got<Whole<Release>>;
        recent_releases(first: NonZeroU32) -> Got<Took<Release>>;
        latest_release() -> Got<Option<Release>>;
        release(tag: &TagName) -> Got<Release>;
        download(tag: &TagName, file: &FileName, limit: u64, into: &mut dyn std::io::Write) -> Did;
        archive(at: &CommitId, limit: u64, into: &mut dyn std::io::Write) -> Did;
        delta(from: Option<&Cursor>, bound: Bound) -> Got<ChangeDelta>;
        remote(access: Access) -> Got<Remote>;
        diff(no: ChangeNo, limit: u64, into: &mut dyn std::io::Write) -> Did;
        merge_ways() -> Got<MergeWays>;
    );
    fn untold(&self) -> Vec<Untold> {
        self.inner.untold()
    }
}

impl<T: ?Sized + Identity> Identity for Counted<T> {
    pass!(
        me() -> Got<Account>;
        standing(who: &AccountId) -> Got<Standing>;
        account_by_login(login: &Login) -> Got<Account>;
        assignable(who: &AccountId) -> Got<bool>;
        public() -> Got<bool>;
    );
}

impl<T: ?Sized + Board> Board for Counted<T> {
    pass!(
        open_work(ask: &BoardAsk, bound: Bound) -> Got<OpenWork>;
        work_item(key: &TicketKey, ask: &BoardAsk) -> Got<WorkItem>;
        work_items(keys: &[TicketKey], ask: &BoardAsk) -> Vec<(TicketKey, Got<WorkItem>)>;
        closed_work(ask: &BoardAsk, since: At, bound: Bound) -> Got<Whole<(TicketKey, Got<WorkItem>)>>;
        target_work(ask: &BoardAsk, target: &TargetId, bound: Bound) -> Got<Whole<(TicketKey, Got<WorkItem>)>>;
        open_changes(ask: &ChangeAsk, bound: Bound) -> Got<Whole<ChangeItem>>;
        as_blockers(numbers: &[NonZeroU64]) -> Vec<(NonZeroU64, Got<Blocker>)>;
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_ports::fake::{FakeSite, World};

    /// The code host's diff and merge ways reach the site through the
    /// counted handle, each counted as every read is: neither answers the
    /// trait's own refusal.
    #[test]
    fn the_diff_and_the_merge_ways_pass_and_are_counted() {
        let w = World::new().change(50, "work", |c| c.title("work"));
        w.put_file("work", "notes.txt", b"the work");
        let calls = Arc::new(AtomicU64::new(0));
        let inner = FakeSite::new(&w)
            .code_host(&Actor::Ours(Scope::Full), Caller::new("test.counted"))
            .expect("the code host opens");
        let mut h = count(inner, &calls);
        let mut diff = Vec::new();
        let no = ChangeNo::new(50).expect("a number");
        assert_eq!(h.diff(no, 1 << 10, &mut diff), Ok(()));
        assert!(!diff.is_empty(), "the diff was written");
        assert!(h.merge_ways().is_ok(), "the merge ways are read");
        assert_eq!(calls.load(Ordering::Relaxed), 2, "each call is counted");
    }

    /// The reads the world's minor 3.1.0 added reach the site through the
    /// counted handles, each call counted once, and what a handle does not
    /// tell is the site's word, counted as no call: it makes none.
    #[test]
    fn the_reads_of_the_minor_pass_and_are_counted() {
        let w = World::same_item().ticket(1, |t| t.title("one"));
        let site = FakeSite::new(&w);
        let (by, c) = (Actor::Ours(Scope::Full), Caller::new("test.counted"));
        let calls = Arc::new(AtomicU64::new(0));
        let keys = [w.key(1)];
        let mut t = count(site.tickets(&by, c).unwrap(), &calls);
        assert!(t.parts_since(&keys)[0].1.is_ok());
        assert!(t.label_names(ALL_MAX).is_ok());
        let mut b = count(site.board(&by, c).unwrap(), &calls);
        assert!(b.work_items(&keys, &BoardAsk::new(Depth::All))[0].1.is_ok());
        assert_eq!(calls.load(Ordering::Relaxed), 3);
        let told: [Untold; 0] = [];
        assert_eq!(
            count(site.blueprints(&by, c).unwrap(), &calls).untold(),
            told
        );
        assert_eq!(
            count(site.code_host(&by, c).unwrap(), &calls).untold(),
            told
        );
        assert_eq!(calls.load(Ordering::Relaxed), 3);
    }
}
