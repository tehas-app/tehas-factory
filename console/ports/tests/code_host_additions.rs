//! The laws of `set-draft`, `merge-as`, `diff` and `merge-ways` against the
//! fake, their scopes, `Faulty` over them, the read-only answer of a host
//! that does not have them, and a broken fake each law catches.

use tehas_ports::fake::{CodeHostOp, FakeSite, Fault, Faulty, Op, World, OPERATOR};
use tehas_ports::laws;
use tehas_ports::*;

const C: Caller = Caller::new("test.code-host-additions");

fn full() -> Actor {
    Actor::Ours(Scope::Full)
}

fn cn(n: u64) -> ChangeNo {
    ChangeNo::new(n).unwrap()
}

fn both() -> [World; 2] {
    [World::same_item(), World::split()]
}

/// The number of the first change of each setup.
fn first_change(w: &World) -> u64 {
    match w.key(1) {
        TicketKey::Number(_) => 50,
        TicketKey::Key(_) => 501,
    }
}

fn ok(law: laws::Law) {
    if let Err(e) = law {
        panic!("{}: {}", e.law, e.what);
    }
}

fn writes(w: &World, actor: &Actor) -> Box<dyn CodeHostWrites + Send> {
    FakeSite::new(w).code_host_writes(actor, C).unwrap()
}

#[test]
fn merge_as_at_a_moved_head_is_a_conflict() {
    for w in both() {
        let no = first_change(&w);
        let w = w.change(no, "work", |c| c.title("work"));
        let pusher = w.clone();
        ok(laws::code_host::merge_as_at_a_moved_head_is_a_conflict(
            writes(&w, &full()).as_mut(),
            cn(no),
            &mut |b: &Branch| {
                pusher.push(b.as_str(), "more work", OPERATOR);
            },
        ));
    }
}

#[test]
fn merge_as_drops_the_head_only_after_the_merge() {
    for w in both() {
        let no = first_change(&w);
        let w = w
            .change(no, "drop", |c| c.title("drop"))
            .change(no + 1, "keep", |c| c.title("keep"));
        let sent = w.sent();
        ok(
            laws::code_host::merge_as_drops_the_head_only_after_the_merge(
                writes(&w, &full()).as_mut(),
                cn(no),
                cn(no + 1),
            ),
        );
        assert!(w.sent() > sent);
        let merged: Vec<_> = w
            .wrote()
            .into_iter()
            .filter(|r| r.what.kind() == WriteKind::MergeAs)
            .collect();
        assert_eq!(merged.len(), 2, "the refused merge is not written");
    }
}

#[test]
fn merge_as_drops_no_branch_of_another_project() {
    for w in both() {
        let no = first_change(&w);
        let w = w.change(no, "theirs", |c| c.title("theirs").fork(true));
        let mut h = writes(&w, &full());
        ok(laws::code_host::merge_as_drops_no_branch_of_another_project(h.as_mut(), cn(no)));
        // Asked to keep the branch, the merge goes on.
        let head = w.head("theirs").unwrap();
        h.merge_as(cn(no), &head, MergeHow::Squash, None, false)
            .unwrap();
        assert_eq!(w.head("theirs"), Some(head));
    }
}

#[test]
fn merge_as_sets_a_subject_or_refuses_it() {
    for w in both() {
        let no = first_change(&w);
        let w = w.change(no, "work", |c| c.title("work"));
        let mut h = writes(&w, &full());
        let head = w.head("work").unwrap();
        // A subject of two lines is no subject.
        assert_eq!(
            h.merge_as(cn(no), &head, MergeHow::Merge, Some("one\ntwo"), false),
            Err(Outcome::Refused(Refusal::Invalid))
        );
        ok(laws::code_host::merge_as_sets_a_subject_or_refuses_it(
            h.as_mut(),
            cn(no),
            "Land the work",
        ));
        let last = w.wrote().pop().unwrap();
        assert_eq!(
            last.what,
            Write::MergeAs {
                no: cn(no),
                head,
                how: MergeHow::Squash,
                subject: Some("Land the work".into()),
                drop_head: false,
            }
        );
    }
}

#[test]
fn set_draft_goes_both_ways() {
    for w in both() {
        let no = first_change(&w);
        let w = w.change(no, "work", |c| c.title("work"));
        ok(laws::code_host::set_draft_goes_both_ways(
            writes(&w, &full()).as_mut(),
            cn(no),
        ));
    }
}

#[test]
fn a_diff_past_its_limit_is_too_large() {
    for w in both() {
        let no = first_change(&w);
        let w = w.change(no, "work", |c| c.title("work"));
        w.put_file("work", "notes.txt", &[b'x'; 64]);
        let mut h = FakeSite::new(&w).code_host(&full(), C).unwrap();
        ok(laws::code_host::a_diff_past_its_limit_is_too_large(
            h.as_mut(),
            cn(no),
            20,
        ));
        let mut diff = Vec::new();
        h.diff(cn(no), 1 << 10, &mut diff).unwrap();
        assert!(diff.starts_with(b"+++ notes.txt\n"), "{diff:?}");
        let mut none = Vec::new();
        assert_eq!(
            h.diff(cn(no + 7), 1 << 10, &mut none),
            Err(Outcome::NotFound)
        );
    }
}

#[test]
fn merge_ways_are_the_projects() {
    let w = World::new();
    let mut h = FakeSite::new(&w).code_host(&full(), C).unwrap();
    let mut every = MergeWays::new();
    (every.merge, every.squash, every.rebase) = (true, true, true);
    ok(laws::code_host::merge_ways_are_the_projects(
        h.as_mut(),
        every,
    ));
    let mut squash = MergeWays::new();
    squash.squash = true;
    let w = World::new().merge_ways(squash);
    let mut h = FakeSite::new(&w).code_host(&full(), C).unwrap();
    ok(laws::code_host::merge_ways_are_the_projects(
        h.as_mut(),
        squash,
    ));
    // The law catches a host that answers other ways.
    let e = laws::code_host::merge_ways_are_the_projects(h.as_mut(), every).unwrap_err();
    assert_eq!(e.law, "code_host::merge_ways_are_the_projects");
}

/// Change 50 opened by the factory, 51 by alice.
fn scope_world() -> World {
    World::new()
        .change(50, "work", |c| c.title("work"))
        .change(51, "theirs", |c| c.title("theirs").author("alice"))
}

#[test]
fn merge_as_needs_the_merge_grant() {
    const LAW: &str = "scopes::merge_as_needs_the_merge_grant";
    let run = |actor: Actor| {
        let w = scope_world();
        let head = w.head("work").unwrap();
        laws::scopes::merge_as_needs_the_merge_grant(writes(&w, &actor).as_mut(), cn(50), &head)
    };
    for scope in [Scope::Agent, Scope::Cycle, Scope::Session] {
        ok(run(Actor::Ours(scope)));
    }
    // Too much: the full scope and the grant merge.
    for actor in [full(), Actor::Ours(Scope::CycleMerge)] {
        assert_eq!(run(actor).unwrap_err().law, LAW);
    }
}

#[test]
fn a_cycle_with_the_merge_grant_merges_as_its_own_change() {
    const LAW: &str = "scopes::a_cycle_with_the_merge_grant_merges_as_its_own_change";
    let run = |actor: Actor| {
        let w = scope_world();
        let own = w.head("work").unwrap();
        let other = w.head("theirs").unwrap();
        laws::scopes::a_cycle_with_the_merge_grant_merges_as_its_own_change(
            writes(&w, &actor).as_mut(),
            (cn(50), &own),
            (cn(51), &other),
        )
    };
    ok(run(Actor::Ours(Scope::CycleMerge)));
    // Too much: the full scope merges another's change. Too little: a
    // cycle's without the grant merges nothing.
    for actor in [full(), Actor::Ours(Scope::Cycle)] {
        assert_eq!(run(actor).unwrap_err().law, LAW);
    }
}

#[test]
fn a_cycle_sets_a_draft() {
    const LAW: &str = "scopes::a_cycle_sets_a_draft";
    let run = |actor: Actor| {
        let w = scope_world();
        laws::scopes::a_cycle_sets_a_draft(writes(&w, &actor).as_mut(), cn(50))
    };
    for scope in [
        Scope::Cycle,
        Scope::CycleMerge,
        Scope::Session,
        Scope::Agent,
    ] {
        ok(run(Actor::Ours(scope)));
    }
    // Too little: a site that refuses a cycle's draft breaks it.
    let w = scope_world();
    let site =
        Faulty::new(FakeSite::new(&w)).on(Op::CodeHost(CodeHostOp::SetDraft), Fault::Forbidden);
    let mut h = site
        .code_host_writes(&Actor::Ours(Scope::Cycle), C)
        .unwrap();
    let e = laws::scopes::a_cycle_sets_a_draft(h.as_mut(), cn(50)).unwrap_err();
    assert_eq!(e.law, LAW);
}

#[test]
fn faulty_answers_its_fault_for_the_new_methods_and_writes_nothing() {
    let w = scope_world();
    let head = w.head("work").unwrap();
    for op in [CodeHostOp::SetDraft, CodeHostOp::MergeAs] {
        assert!(Op::CodeHost(op).is_write(), "{op:?}");
        assert_eq!(Op::CodeHost(op).pool(), Pool::Writes);
    }
    for op in [CodeHostOp::Diff, CodeHostOp::MergeWays] {
        assert!(!Op::CodeHost(op).is_write(), "{op:?}");
    }
    let site = Faulty::new(FakeSite::new(&w))
        .on(Op::CodeHost(CodeHostOp::SetDraft), Fault::Forbidden)
        .on(Op::CodeHost(CodeHostOp::MergeAs), Fault::Forbidden)
        .on(Op::CodeHost(CodeHostOp::Diff), Fault::TooLarge)
        .on(Op::CodeHost(CodeHostOp::MergeWays), Fault::Timeout);
    let mut h = site.code_host_writes(&full(), C).unwrap();
    let wrote = w.wrote().len();
    assert_eq!(h.set_draft(cn(50), true), Err(Outcome::Forbidden));
    assert_eq!(
        h.merge_as(cn(50), &head, MergeHow::Squash, None, true),
        Err(Outcome::Forbidden)
    );
    assert_eq!(w.wrote().len(), wrote);
    assert_eq!(w.head("work"), Some(head));
    let mut into = Vec::new();
    assert_eq!(
        h.diff(cn(50), 1 << 10, &mut into),
        Err(Outcome::Unread(Unread::TooLarge))
    );
    assert!(matches!(
        h.merge_ways(),
        Err(Outcome::Unavailable {
            why: Passing::Timeout,
            ..
        })
    ));
    // Untold, each passes to the site.
    let site = Faulty::new(FakeSite::new(&w));
    let mut h = site.code_host_writes(&full(), C).unwrap();
    h.set_draft(cn(50), true).unwrap();
    assert!(h.change(cn(50), ALL_MAX).unwrap().digest.draft);
    assert!(h.merge_ways().unwrap().squash);
}

/// The impls of a code host whose methods are those of the handle it
/// holds as `.0`, but the four new ones: those are the traits' own, or
/// `$extra`.
macro_rules! forwarding {
    ($ty:ty { $($extra:item)* }) => {
impl Reports for $ty {
    fn take_reports(&mut self) -> Got<Vec<Report>> {
        self.0.take_reports()
    }
}

impl Cites for $ty {
    fn cite(&self, what: &Cite) -> String {
        self.0.cite(what)
    }
    fn link(&self, what: &Cite) -> Option<WebLink> {
        self.0.link(what)
    }
}

impl CodeHost for $ty {
    fn facts(&mut self) -> Got<Facts> {
        self.0.facts()
    }
    fn branch(&mut self, name: &Branch) -> Got<Option<CommitId>> {
        self.0.branch(name)
    }
    fn file(&mut self, path: &RepoPath, at: &Rev, limit: u64) -> Got<Vec<u8>> {
        self.0.file(path, at, limit)
    }
    fn changes(&mut self, filter: &ChangeFilter, bound: Bound) -> Got<Whole<ChangeDigest>> {
        self.0.changes(filter, bound)
    }
    fn change(&mut self, no: ChangeNo, bound: Bound) -> Got<Change> {
        self.0.change(no, bound)
    }
    fn changed_files(&mut self, no: ChangeNo, bound: Bound) -> Got<Whole<ChangedFile>> {
        self.0.changed_files(no, bound)
    }
    fn activity(&mut self, no: ChangeNo, window: Window) -> Got<Took<ChangeEvent>> {
        self.0.activity(no, window)
    }
    fn checks(&mut self, at: &CommitId, name: Option<&str>) -> Got<Checks> {
        self.0.checks(at, name)
    }
    fn tags(&mut self, bound: Bound) -> Got<Whole<Tag>> {
        self.0.tags(bound)
    }
    fn recent_tags(&mut self, first: std::num::NonZeroU32) -> Got<Took<Tag>> {
        self.0.recent_tags(first)
    }
    fn resolve_tag(&mut self, name: &TagName) -> Got<CommitId> {
        self.0.resolve_tag(name)
    }
    fn releases(&mut self, bound: Bound) -> Got<Whole<Release>> {
        self.0.releases(bound)
    }
    fn recent_releases(&mut self, first: std::num::NonZeroU32) -> Got<Took<Release>> {
        self.0.recent_releases(first)
    }
    fn latest_release(&mut self) -> Got<Option<Release>> {
        self.0.latest_release()
    }
    fn release(&mut self, tag: &TagName) -> Got<Release> {
        self.0.release(tag)
    }
    fn download(
        &mut self,
        tag: &TagName,
        file: &FileName,
        limit: u64,
        into: &mut dyn std::io::Write,
    ) -> Did {
        self.0.download(tag, file, limit, into)
    }
    fn archive(&mut self, at: &CommitId, limit: u64, into: &mut dyn std::io::Write) -> Did {
        self.0.archive(at, limit, into)
    }
    fn delta(&mut self, from: Option<&Cursor>, bound: Bound) -> Got<ChangeDelta> {
        self.0.delta(from, bound)
    }
    fn remote(&mut self, access: Access) -> Got<Remote> {
        self.0.remote(access)
    }
}

impl CodeHostWrites for $ty {
    fn open_change(&mut self, new: &NewChange) -> Got<Posted<ChangeNo>> {
        self.0.open_change(new)
    }
    fn edit_change(
        &mut self,
        no: ChangeNo,
        title: Option<&str>,
        body: Option<&str>,
        markers: &MarkerEdit,
    ) -> Got<WebLink> {
        self.0.edit_change(no, title, body, markers)
    }
    fn mark_change(&mut self, no: ChangeNo, mark: &Mark) -> Did {
        self.0.mark_change(no, mark)
    }
    fn unmark_change(&mut self, no: ChangeNo, mark: &Mark) -> Did {
        self.0.unmark_change(no, mark)
    }
    fn comment_change(
        &mut self,
        no: ChangeNo,
        body: &str,
        markers: &[Marker],
    ) -> Got<Posted<CommentId>> {
        self.0.comment_change(no, body, markers)
    }
    fn close_change(&mut self, no: ChangeNo) -> Did {
        self.0.close_change(no)
    }
    fn merge(&mut self, no: ChangeNo, head: &CommitId, how: MergeHow) -> Did {
        self.0.merge(no, head, how)
    }
    fn propose(
        &mut self,
        p: &Proposal,
        files: &dyn Blobs,
    ) -> Result<Proposed, Applied<ProposalPart>> {
        self.0.propose(p, files)
    }
    fn tag(&mut self, name: &TagName, at: &CommitId) -> Did {
        self.0.tag(name, at)
    }
    $($extra)*
}
    };
}

/// A code host of an adapter that came before these methods.
struct Older(Box<dyn CodeHostWrites + Send>);

forwarding!(Older {});

/// A broken host that deletes the head before it knows the merge is made.
struct DropsFirst(Box<dyn CodeHostWrites + Send>, World);

forwarding!(DropsFirst {
    fn merge_as(
        &mut self,
        no: ChangeNo,
        head: &CommitId,
        how: MergeHow,
        subject: Option<&str>,
        drop_head: bool,
    ) -> Did {
        if drop_head {
            let branch = self.0.change(no, ALL_MAX)?.digest.head;
            self.1.forget_branch(branch.as_str());
        }
        self.0.merge_as(no, head, how, subject, false)
    }
});

#[test]
fn a_host_without_the_new_methods_refuses_them_unsupported_and_sends_nothing() {
    let w = scope_world();
    let head = w.head("work").unwrap();
    let mut h = Older(writes(&w, &full()));
    let sent = w.sent();
    let unsupported = Err(Outcome::Refused(Refusal::Unsupported));
    assert_eq!(h.set_draft(cn(50), true), unsupported);
    assert_eq!(
        h.merge_as(cn(50), &head, MergeHow::Squash, Some("s"), true),
        unsupported
    );
    let mut into = Vec::new();
    assert_eq!(h.diff(cn(50), 1 << 10, &mut into), unsupported);
    assert!(into.is_empty());
    assert_eq!(h.merge_ways(), Err(Outcome::Refused(Refusal::Unsupported)));
    assert_eq!(w.sent(), sent);
    // A law of them then fails, naming the refusal.
    let e = laws::code_host::set_draft_goes_both_ways(&mut h, cn(50)).unwrap_err();
    let refused = Outcome::Refused(Refusal::Unsupported).line();
    assert_eq!(e.what, format!("the draft: {refused}"));
    assert!(!h.change(cn(50), ALL_MAX).unwrap().digest.draft);
}

#[test]
fn a_host_that_drops_the_head_first_breaks_the_order() {
    let w = World::new()
        .change(50, "drop", |c| c.title("drop"))
        .change(51, "keep", |c| c.title("keep"));
    let mut h = DropsFirst(writes(&w, &full()), w.clone());
    let e = laws::code_host::merge_as_drops_the_head_only_after_the_merge(&mut h, cn(50), cn(51))
        .unwrap_err();
    assert_eq!(
        e.law,
        "code_host::merge_as_drops_the_head_only_after_the_merge"
    );
    let w = World::new().change(50, "work", |c| c.title("work"));
    let pusher = w.clone();
    let mut h = DropsFirst(writes(&w, &full()), w.clone());
    let e = laws::code_host::merge_as_at_a_moved_head_is_a_conflict(&mut h, cn(50), &mut |b| {
        pusher.push(b.as_str(), "more work", OPERATOR);
    })
    .unwrap_err();
    assert_eq!(e.law, "code_host::merge_as_at_a_moved_head_is_a_conflict");
}
