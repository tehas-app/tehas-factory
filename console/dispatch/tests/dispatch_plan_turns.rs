//! Starting a planning turn, its record, and the turns that fail or are cut
//! off. The answers of the site are the ports' fake, served as the
//! operator's site; what the laws once read of the calls to gh they now
//! read of the writes the fake took and of no gh running at all.

mod common;

use common::Part::{Off, On};
use common::{
    has, jq, label_of_mark, lacks, no_pinned_tool_ran, patched_of, pins_saved, plan_body, re_serve,
    said_of, World, PLAN_PIN,
};
use serde_json::{json, Value};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp};
use tehas_ports::{Act, At, Mark, State, TicketKey};

/// `filter` of #7's session on record, through jq.
fn rec_jq(w: &World, filter: &str) -> Value {
    v(&jq(filter, &w.rec().to_string()))
}

fn v(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

/// The record of #7 as the store had it at the mark, or the fake plan at
/// the turn.
fn seen(w: &World, name: &str) -> Value {
    let text = fs::read_to_string(w.t().join("calls").join(name)).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or(Value::Null)
}

fn known(w: &World) -> Value {
    let q = w.row(&["question-known", "7", "--id", "4001"]);
    json!([q["known"], q["answered"]])
}

fn briefs(dir: &Path) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|e| {
            let p = e.path();
            let own = usize::from(e.file_name().to_string_lossy().starts_with("plan-7.brief."));
            own + if p.is_dir() { briefs(&p) } else { 0 }
        })
        .sum()
}

/// #7's keep directory, named as the served project names it.
fn keep7(w: &World, site: &tehas_ports::fake::World) -> PathBuf {
    let project = site.project();
    let slug = project.as_str().rsplit('/').next().unwrap_or("widget");
    w.home.join(format!("work/{slug}-plan-7.keep"))
}

fn turn_line(w: &World, site: &tehas_ports::fake::World) -> String {
    let record = w.record().display().to_string();
    let keep = keep7(w, site).display().to_string();
    format!("7 --out {record}.out --keep {keep} --session abc-123 --answer {keep}/answer.md")
}

fn is_planning(mark: &Mark) -> bool {
    match mark {
        Mark::Project(n) => n.as_str() == label_of_mark("State::Planning"),
        Mark::State(State::Planning) => true,
        _ => false,
    }
}

/// The site wrapper that writes #7's store-side record to
/// `calls/record.at-mark` at the moment a planning mark is sent: what the
/// stub gh of the planning laws once captured, kept on the served branch.
struct AtMark {
    inner: Arc<dyn tehas_ports::Site>,
    store: PathBuf,
    home: PathBuf,
    calls: PathBuf,
    world: tehas_ports::fake::World,
    slug: String,
    next: std::sync::Mutex<u64>,
}

impl AtMark {
    fn snap(&self, n: u64) {
        let out = match File::create(self.calls.join("record.at-mark")) {
            Ok(f) => f,
            Err(_) => return,
        };
        let _ = Command::new(&self.store)
            .env("TEHAS_HOME", &self.home)
            .args(["plan-show", &n.to_string()])
            .stdout(out)
            .stdin(std::process::Stdio::null())
            .status();
    }
}

/// The writes handle that snapshots the record when the planning mark goes
/// out; every other call forwards as it is.
struct MarkSpy {
    inner: Box<dyn tehas_ports::TicketWrites + Send>,
    at: AtMark,
}

impl tehas_ports::Reports for MarkSpy {
    fn take_reports(&mut self) -> tehas_ports::Got<Vec<tehas_ports::Report>> {
        self.inner.take_reports()
    }
}

impl tehas_ports::Cites for MarkSpy {
    fn cite(&self, what: &tehas_ports::Cite) -> String {
        self.inner.cite(what)
    }
    fn link(&self, what: &tehas_ports::Cite) -> Option<tehas_ports::WebLink> {
        self.inner.link(what)
    }
}

impl tehas_ports::Tickets for MarkSpy {
    fn what_is(&mut self, number: std::num::NonZeroU64) -> tehas_ports::Got<tehas_ports::Item> {
        self.inner.what_is(number)
    }
    fn count(&mut self, filter: &tehas_ports::Filter) -> tehas_ports::Got<u64> {
        self.inner.count(filter)
    }
    fn kinds(&mut self) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::Kind>> {
        self.inner.kinds()
    }
    fn targets(
        &mut self,
        bound: tehas_ports::Bound,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::Target>> {
        self.inner.targets(bound)
    }
    fn ticket(
        &mut self,
        key: &TicketKey,
        depth: tehas_ports::Depth,
        history: Option<tehas_ports::Window>,
    ) -> tehas_ports::Got<tehas_ports::Ticket> {
        self.inner.ticket(key, depth, history)
    }
    fn what_are(
        &mut self,
        numbers: &[std::num::NonZeroU64],
    ) -> Vec<(std::num::NonZeroU64, tehas_ports::Got<tehas_ports::Item>)> {
        self.inner.what_are(numbers)
    }
    fn list(
        &mut self,
        filter: &tehas_ports::Filter,
        bound: tehas_ports::Bound,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::TicketDigest>> {
        self.inner.list(filter, bound)
    }
    fn recent(
        &mut self,
        filter: &tehas_ports::Filter,
        first: std::num::NonZeroU32,
    ) -> tehas_ports::Got<tehas_ports::Took<tehas_ports::TicketDigest>> {
        self.inner.recent(filter, first)
    }
    fn several(
        &mut self,
        keys: &[TicketKey],
    ) -> Vec<(TicketKey, tehas_ports::Got<tehas_ports::TicketDigest>)> {
        self.inner.several(keys)
    }
    fn several_with_closers(
        &mut self,
        keys: &[TicketKey],
    ) -> Vec<(TicketKey, tehas_ports::Got<tehas_ports::WithCloser>)> {
        self.inner.several_with_closers(keys)
    }
    fn history(
        &mut self,
        key: &TicketKey,
        window: tehas_ports::Window,
        only: Option<&[tehas_ports::HappenedKind]>,
    ) -> tehas_ports::Got<tehas_ports::Took<tehas_ports::TicketEvent>> {
        self.inner.history(key, window, only)
    }
    fn notes(
        &mut self,
        key: &TicketKey,
        window: tehas_ports::Window,
    ) -> tehas_ports::Got<tehas_ports::Took<tehas_ports::Comment>> {
        self.inner.notes(key, window)
    }
    fn note_edits(
        &mut self,
        id: &tehas_ports::CommentId,
        bound: tehas_ports::Bound,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::Edit>> {
        self.inner.note_edits(id, bound)
    }
    fn blockers(
        &mut self,
        key: &TicketKey,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::Blocker>> {
        self.inner.blockers(key)
    }
    fn parts(
        &mut self,
        key: &TicketKey,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::Part>> {
        self.inner.parts(key)
    }
    fn closed_since(
        &mut self,
        filter: &tehas_ports::Filter,
        since: tehas_ports::At,
        bound: tehas_ports::Bound,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::ClosedTicket>> {
        self.inner.closed_since(filter, since, bound)
    }
    fn search(
        &mut self,
        words: &str,
        within: tehas_ports::Within,
        open: Option<bool>,
        first: std::num::NonZeroU32,
    ) -> tehas_ports::Got<tehas_ports::Took<tehas_ports::TicketDigest>> {
        self.inner.search(words, within, open, first)
    }
    fn filed_by(
        &mut self,
        by: &tehas_ports::AccountId,
        since: tehas_ports::At,
        bound: tehas_ports::Bound,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::Filed>> {
        self.inner.filed_by(by, since, bound)
    }
    fn find_marked(
        &mut self,
        mark: &Mark,
        kind: &tehas_ports::MarkerKind,
        key: &tehas_ports::MarkerKey,
        open: Option<bool>,
    ) -> tehas_ports::Got<tehas_ports::Whole<TicketKey>> {
        self.inner.find_marked(mark, kind, key, open)
    }
    fn marks(
        &mut self,
        bound: tehas_ports::Bound,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::MarkHeld>> {
        self.inner.marks(bound)
    }
    fn delta(
        &mut self,
        from: Option<&tehas_ports::Cursor>,
        bound: tehas_ports::Bound,
    ) -> tehas_ports::Got<tehas_ports::TicketDelta> {
        self.inner.delta(from, bound)
    }
    fn new_ticket_link(&self, title: &str, text: &str) -> tehas_ports::WebLink {
        self.inner.new_ticket_link(title, text)
    }
}

impl tehas_ports::TicketWrites for MarkSpy {
    fn apply(
        &mut self,
        key: &TicketKey,
        step: &tehas_ports::Step,
    ) -> (
        tehas_ports::Applied<tehas_ports::StepPart>,
        Option<tehas_ports::Posted<tehas_ports::CommentId>>,
    ) {
        self.inner.apply(key, step)
    }
    fn prepare(&mut self) -> Result<(), tehas_ports::Unprepared> {
        self.inner.prepare()
    }
    fn ensure_mark(&mut self, spec: &tehas_ports::MarkSpec) -> tehas_ports::Did {
        self.inner.ensure_mark(spec)
    }
    fn mark(&mut self, key: &TicketKey, mark: &Mark) -> tehas_ports::Did {
        if is_planning(mark) {
            if let TicketKey::Number(n) = key {
                self.at.snap(n.get());
            }
        }
        self.inner.mark(key, mark)
    }
    fn unmark(&mut self, key: &TicketKey, mark: &Mark) -> tehas_ports::Did {
        self.inner.unmark(key, mark)
    }
    fn close(&mut self, key: &TicketKey, reason: &tehas_ports::CloseReason) -> tehas_ports::Did {
        self.inner.close(key, reason)
    }
    /// Notes go on with a comment id the store can keep: the fake gives a
    /// fresh id of its own, "comment-N", which `question_post` cannot read
    /// as a comment id. The note is written as the fake writes it; the id
    /// answered back is a number, as the stub gh answered one.
    fn note(
        &mut self,
        key: &TicketKey,
        body: &str,
        markers: &[tehas_ports::Marker],
    ) -> tehas_ports::Got<tehas_ports::Posted<tehas_ports::CommentId>> {
        let posted = self.inner.note(key, body, markers)?;
        if !matches!(key, TicketKey::Number(_)) {
            return Ok(posted);
        }
        let id = {
            let mut next = self.at.next.lock().unwrap_or_else(|p| p.into_inner());
            *next += 1;
            *next
        };
        Ok(tehas_ports::Posted::new(
            tehas_ports::CommentId::new(id.to_string()),
            posted.link,
        ))
    }
    fn file(
        &mut self,
        new: &tehas_ports::NewTicket,
    ) -> tehas_ports::Got<tehas_ports::Posted<TicketKey>> {
        self.inner.file(new)
    }
    fn edit(
        &mut self,
        key: &TicketKey,
        title: Option<&str>,
        text: Option<&str>,
        markers: &tehas_ports::MarkerEdit,
        since: &tehas_ports::Revision,
    ) -> tehas_ports::Got<tehas_ports::WebLink> {
        self.inner.edit(key, title, text, markers, since)
    }
    fn set_kind(&mut self, key: &TicketKey, kind: Option<&tehas_ports::Kind>) -> tehas_ports::Did {
        self.inner.set_kind(key, kind)
    }
    fn wait_on(&mut self, key: &TicketKey, on: &tehas_ports::Item) -> tehas_ports::Did {
        self.inner.wait_on(key, on)
    }
    fn stop_waiting(&mut self, key: &TicketKey, on: &tehas_ports::Item) -> tehas_ports::Did {
        self.inner.stop_waiting(key, on)
    }
    fn assign(&mut self, key: &TicketKey, who: &tehas_ports::AccountId) -> tehas_ports::Did {
        self.inner.assign(key, who)
    }
    fn add_part(&mut self, parent: &TicketKey, child: &TicketKey) -> tehas_ports::Did {
        self.inner.add_part(parent, child)
    }
    fn new_target(
        &mut self,
        title: &str,
        due: Option<tehas_ports::At>,
    ) -> tehas_ports::Got<tehas_ports::TargetId> {
        self.inner.new_target(title, due)
    }
    fn edit_target(
        &mut self,
        id: &tehas_ports::TargetId,
        edit: &tehas_ports::TargetEdit,
    ) -> tehas_ports::Did {
        self.inner.edit_target(id, edit)
    }
    fn set_target(
        &mut self,
        key: &TicketKey,
        target: Option<&tehas_ports::TargetId>,
    ) -> tehas_ports::Did {
        self.inner.set_target(key, target)
    }
}

impl tehas_ports::Site for AtMark {
    fn configure_instance(&self, words: &tehas_ports::InstanceWords) {
        self.inner.configure_instance(words);
    }
    fn realms(&self) -> &[tehas_ports::Realm] {
        self.inner.realms()
    }
    fn tickets(
        &self,
        by: &tehas_ports::Actor,
        caller: tehas_ports::Caller,
    ) -> tehas_ports::Got<Box<dyn tehas_ports::Tickets + Send>> {
        self.inner.tickets(by, caller)
    }
    fn ticket_writes(
        &self,
        by: &tehas_ports::Actor,
        caller: tehas_ports::Caller,
    ) -> tehas_ports::Got<Box<dyn tehas_ports::TicketWrites + Send>> {
        let inner = self.inner.ticket_writes(by, caller)?;
        Ok(Box::new(MarkSpy {
            inner,
            at: AtMark {
                inner: self.inner.clone(),
                store: self.store.clone(),
                home: self.home.clone(),
                calls: self.calls.clone(),
                world: self.world.clone(),
                slug: self.slug.clone(),
                next: std::sync::Mutex::new(*self.next.lock().unwrap_or_else(|p| p.into_inner())),
            },
        }))
    }
    fn blueprints(
        &self,
        by: &tehas_ports::Actor,
        caller: tehas_ports::Caller,
    ) -> tehas_ports::Got<Box<dyn tehas_ports::Blueprints + Send>> {
        self.inner.blueprints(by, caller)
    }
    fn blueprint_writes(
        &self,
        by: &tehas_ports::Actor,
        caller: tehas_ports::Caller,
    ) -> tehas_ports::Got<Box<dyn tehas_ports::BlueprintWrites + Send>> {
        self.inner.blueprint_writes(by, caller)
    }
    fn code_host(
        &self,
        by: &tehas_ports::Actor,
        caller: tehas_ports::Caller,
    ) -> tehas_ports::Got<Box<dyn tehas_ports::CodeHost + Send>> {
        self.inner.code_host(by, caller)
    }
    fn code_host_writes(
        &self,
        by: &tehas_ports::Actor,
        caller: tehas_ports::Caller,
    ) -> tehas_ports::Got<Box<dyn tehas_ports::CodeHostWrites + Send>> {
        self.inner.code_host_writes(by, caller)
    }
    fn identity(
        &self,
        by: &tehas_ports::Actor,
        caller: tehas_ports::Caller,
    ) -> tehas_ports::Got<Box<dyn tehas_ports::Identity + Send>> {
        self.inner.identity(by, caller)
    }
    fn board(
        &self,
        by: &tehas_ports::Actor,
        caller: tehas_ports::Caller,
    ) -> tehas_ports::Got<Box<dyn tehas_ports::Board + Send>> {
        self.inner.board(by, caller)
    }
    fn meter(&self) -> Vec<tehas_ports::MeterRow> {
        self.inner.meter()
    }
    fn mark_name(&self, mark: &Mark) -> String {
        self.inner.mark_name(mark)
    }
    fn read_names(&self, text: &str) -> tehas_ports::Got<Vec<tehas_ports::Named>> {
        self.inner.read_names(text)
    }
    fn read_page(
        &self,
        page: &tehas_ports::SitePage,
    ) -> tehas_ports::Got<Option<tehas_ports::WebLink>> {
        self.inner.read_page(page)
    }
    fn until(&self, until: tehas_ports::At) -> std::sync::Arc<dyn tehas_ports::Site> {
        let next = *self.next.lock().unwrap_or_else(|p| p.into_inner());
        std::sync::Arc::new(Self {
            inner: self.inner.until(until),
            store: self.store.clone(),
            home: self.home.clone(),
            calls: self.calls.clone(),
            world: self.world.clone(),
            slug: self.slug.clone(),
            next: std::sync::Mutex::new(next),
        })
    }
}

/// The served host of the planning laws: `world` as the operator's site,
/// the record kept at the mark, and no gh to run. With `fault`, the site
/// answers it for every mark write, as the stub gh's `edit-fails` did.
fn served_turns(
    world: &tehas_ports::fake::World,
    name: &str,
    fault: Option<(Op, Fault)>,
) -> (World, tehas_adapter_api::serve::Served) {
    // The fault answers below the record snapshot, so the mark is seen at
    // the moment it is refused; the ids are cleaned where the store can
    // keep them.
    let fake = FakeSite::new(world);
    let inner: Arc<dyn tehas_ports::Site> = match fault {
        Some((op, f)) => Arc::new(Faulty::new(fake).on(op, f)),
        None => Arc::new(fake),
    };
    served_on(world, name, inner)
}

/// The same host on `inner`, a site of `world`.
fn served_on(
    world: &tehas_ports::fake::World,
    name: &str,
    inner: Arc<dyn tehas_ports::Site>,
) -> (World, tehas_adapter_api::serve::Served) {
    let w = World::new(name);
    let site: Arc<dyn tehas_ports::Site> = Arc::new(common::CleanIds::new(inner));
    let at = AtMark {
        inner: site,
        store: w.t().join("store-bin"),
        home: w.home.clone(),
        calls: w.t().join("calls"),
        world: world.clone(),
        slug: world
            .project()
            .as_str()
            .rsplit('/')
            .next()
            .unwrap_or("widget")
            .to_string(),
        next: std::sync::Mutex::new(5000),
    };
    let served = tehas_adapter_api::serve::Served::temp(Arc::new(at)).expect("the sockets bind");
    w.home_file("libexec/tehas-adapter", "");
    let token = w.home.join("bin/tehasbot");
    fs::create_dir_all(token.parent().unwrap()).unwrap();
    tehas_core::testing::write_exe(
        &token,
        "#!/bin/sh\nprintf '%s\\n' \"$*\" >>\"$T/calls/tehasbot\"\necho ghs_app\n",
    )
    .unwrap();
    let (sock, dir) = served.env();
    w.env(sock, &dir.to_string_lossy());
    w.env(tehas_core::features::TEST_VAR, "adapter");
    // The checkout is a clone of the setting, whatever the site names.
    let repo = world.project().as_str().to_string();
    let origin = format!("https://example.test/{repo}.git");
    let config = w.checkout().join(".git/config");
    let text = fs::read_to_string(&config).unwrap();
    let upstream = w.upstream().display().to_string();
    assert!(text.contains(&upstream), "{text}");
    fs::write(&config, text.replace(&upstream, &origin)).unwrap();
    w.slots(
        1,
        &[
            &format!("TEHAS_REPO={repo}"),
            &format!("TEHAS_WORK_REPO={}", w.checkout().display()),
        ],
    );
    common::bot_by_login(&w);
    pins_saved(&w, &[("tehas:plan", PLAN_PIN)]);
    (w, served)
}

/// The site's #7 marked for planning by alice, what the planning law's
/// `to_plan` gave the stub gh.
fn to_plan_site() -> tehas_ports::fake::World {
    let site = tehas_ports::fake::World::new();
    let plan = common::plan_mark(&site);
    let asked = common::credited_mark(
        &site,
        plan.clone(),
        "alice",
        tehas_core::time::now() - 120,
        PLAN_PIN,
    );
    site.ticket(7, |t| {
        t.title("Faster search")
            .text("Make it fast.")
            .mark(plan)
            .seeded(asked)
    })
}

/// The site's #7 with its planning question open after one turn, its second
/// option chosen by alice's reply: what the planning law's `planning` and
/// `comments` gave the stub gh.
fn question_site(turn: u64) -> tehas_ports::fake::World {
    let site = tehas_ports::fake::World::new();
    let now = tehas_core::time::now();
    site.ticket(7, |t| {
        t.title("Faster search")
            .text("Make it fast.")
            .mark(Mark::State(State::Question))
            .note(
                4001,
                "tehas-bot",
                At::new(now - 60),
                &plan_body(" ", " ", " ", turn, ""),
            )
            .note(4002, "alice", At::new(now - 30), "2")
    })
}

/// What the planning law seeded on record before the poll: `planning`'s
/// session of one turn, with the question open.
fn planning(w: &World) {
    w.t_plan(
        7,
        json!({"session": "abc-123", "turns": 1, "options": ["Adopt all", "Change some"],
            "pending": false, "failed": false, "comment": 4001}),
    );
}

#[test]
fn a_session_does_not_start_when_the_issue_cannot_be_marked_as_planning() {
    let world = to_plan_site();
    let (w, served) = served_turns(
        &world,
        "plan-turns",
        Some((Op::Tickets(TicketsOp::Mark), Fault::Forbidden)),
    );
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 1, "{}", r.out);
    assert_eq!(w.plan_calls(), "");
    assert_eq!(w.notes_any(), 0);
    has(
        &r.out,
        "ERROR: could not mark #7 as planning, not starting a turn",
    );
    assert_eq!(w.rec(), Value::Null);
    assert_eq!(briefs(&w.home.join("tmp")), 0);
    no_pinned_tool_ran(&w);
}

#[test]
fn the_turn_is_on_record_as_running_before_the_issue_is_marked() {
    let world = to_plan_site();
    let (w, served) = served_turns(&world, "plan-turns", None);
    let _ = w.poll();
    drop(served);
    let m = seen(&w, "record.at-mark")["planning"].clone();
    assert_eq!(
        json!([
            m["session"],
            m["turns"],
            m["options"],
            m["pending"],
            m["failed"],
            m["running"],
            m["by"],
            m["label"],
            m["comment_id"]
        ]),
        json!([null, 0, [], false, false, true, "alice", "tehas:plan", null])
    );
    assert!(m["started_at"].is_number(), "{m}");
}

#[test]
fn a_session_does_not_start_when_its_record_cannot_be_written_and_the_issue_is_not_marked() {
    let world = to_plan_site();
    let (w, served) = served_turns(&world, "plan-turns", None);
    for (rc, line) in [
        (1, "store: busy #7: the database is locked"),
        (78, "store: corrupt: the file is not a database"),
    ] {
        w.store_refuses("plan-begin 7", rc, line);
        let r = w.poll();
        assert_eq!(r.rc, rc, "{}", r.out);
        if rc == 1 {
            has(
                &r.out,
                "ERROR: could not write the record of #7, not starting a turn (busy)",
            );
        } else {
            has(
                &r.out,
                "ERROR: the state store cannot be used: store: corrupt",
            );
        }
        assert_eq!(w.plan_calls(), "");
        // Nothing of the poll reached the site: no mark, no edit, no note.
        assert_eq!(w.marks(None), 0, "{:?}", w.writes_of(7));
        assert!(patched_of(&world, 7).is_empty(), "the site was edited");
        assert!(said_of(&world, 7).is_empty(), "the site was posted on");
        assert_eq!(w.notes_any(), 0);
    }
    drop(served);
    no_pinned_tool_ran(&w);
}

#[test]
fn a_later_turn_that_cannot_be_marked_leaves_the_record_as_it_was_still_answerable() {
    let world = question_site(1);
    let (w, served) = served_turns(
        &world,
        "plan-turns",
        Some((Op::Tickets(TicketsOp::Mark), Fault::Forbidden)),
    );
    planning(&w);
    let before = rec_jq(&w, "del(.startedAt)");
    let r = w.poll();
    assert_eq!(r.rc, 1, "{}", r.out);
    assert_eq!(w.plan_calls(), "");
    assert_eq!(rec_jq(&w, "del(.startedAt)"), before);
    assert_eq!(
        seen(&w, "record.at-mark")["planning"]["running"],
        json!(true)
    );
    // The question is open again: the answer it had is taken back.
    assert_eq!(known(&w), json!([true, false]));
    drop(served);
    w.clear_calls();
    // The site again with nothing refused: the turn goes on now.
    let served = re_serve(&w, &world);
    let _ = w.poll();
    drop(served);
    has(&w.plan_calls(), &turn_line(&w, &world));
    no_pinned_tool_ran(&w);
}

#[test]
fn while_a_later_turn_runs_the_record_names_no_question() {
    let world = question_site(1);
    let (w, served) = served_turns(&world, "plan-turns", None);
    planning(&w);
    let _ = w.poll();
    drop(served);
    let t = seen(&w, "record.at-turn")["planning"].clone();
    let answer = &t["answers"][0];
    assert!(answer["at"].is_i64(), "{t}");
    assert_eq!(
        json!([
            t["session"],
            t["turns"],
            t["options"],
            t["pending"],
            t["failed"],
            t["running"],
            t["comment_id"],
            t["answers"].as_array().map(Vec::len),
            [answer["turn"], answer["by"], answer["millwright"]]
        ]),
        json!([
            "abc-123",
            1,
            ["Adopt all", "Change some"],
            false,
            false,
            true,
            null,
            1,
            [2, "alice", false]
        ])
    );
    assert!(t["started_at"].is_number(), "{t}");
    // The question answered is answered on record by whoever answered it.
    assert_eq!(known(&w), json!([false, true]));
    no_pinned_tool_ran(&w);
}

#[test]
fn who_started_a_session_and_who_answered_each_turn_stay_on_record_after_the_turn() {
    let world = question_site(2);
    let (w, served) = served_turns(&world, "plan-turns", None);
    planning(&w);
    w.t_plan(
        7,
        json!({"by": "alice", "turns": 2, "options": ["Adopt all", "Change some"], "comment": 4001,
            "answers": [{"turn": 2, "by": "bob", "millwright": false}]}),
    );
    let _ = w.poll();
    drop(served);
    assert_eq!(
        rec_jq(&w, "[.turns, .by, .answers]"),
        v(
            r#"[3,"alice",[{"turn":2,"by":"bob","millwright":false},{"turn":3,"by":"alice","millwright":false}]]"#
        )
    );
    no_pinned_tool_ran(&w);
}

#[test]
fn a_turn_that_fails_keeps_them_too() {
    let world = question_site(1);
    let (w, served) = served_turns(&world, "plan-turns", None);
    planning(&w);
    w.fx("plan-fails", "{\"session\":\"abc-123\"}\n");
    let _ = w.poll();
    drop(served);
    assert_eq!(
        rec_jq(&w, "[.failed, .by, .answers]"),
        v(r#"[true,"alice",[{"turn":2,"by":"alice","millwright":false}]]"#)
    );
    no_pinned_tool_ran(&w);
}

#[test]
fn a_turn_cut_off_before_the_issue_was_marked_is_reported_like_any_cut_off_turn() {
    let world = question_site(1);
    let (w, served) = served_turns(&world, "plan-turns", None);
    planning(&w);
    w.t_plan(
        7,
        json!({"turns": 1, "options": ["Adopt all", "Change some"], "running": true}),
    );
    let _ = w.poll();
    drop(served);
    assert!(
        said_of(&world, 7)
            .iter()
            .any(|b| b.contains("This planning turn did not finish: it was cut off")),
        "{:?}",
        said_of(&world, 7)
    );
    assert!(
        w.changes(
            7,
            &[
                Off(Mark::State(State::Planning)),
                On(Mark::State(State::Question)),
                On(Mark::State(State::NeedsPerson))
            ]
        ),
        "{:?}",
        w.writes_of(7)
    );
    let mut rec = rec_jq(
        &w,
        "[.session, .turns, .options, .pending, .failed, .running, .comment]",
    );
    let comment = rec.as_array_mut().unwrap().pop().unwrap();
    assert_eq!(rec, v(r#"["abc-123",2,[],false,true,false]"#));
    // The question the poll posted stands on record under the id the site
    // gave it, a number: the record's comment is a known question of #7.
    let id = comment.to_string();
    assert!(
        id.parse::<u64>().is_ok(),
        "the record names no posted question: {rec}"
    );
    assert_eq!(
        w.row(&["question-known", "7", "--id", &id])["known"],
        json!(true),
        "{comment}"
    );
    assert_eq!(w.plan_calls(), "");
    no_pinned_tool_ran(&w);
}

#[test]
fn a_first_turn_cut_off_before_the_issue_was_marked_ends_visibly_and_takes_the_plan_label_off() {
    // The mark never happened: the site knows no plan mark of #7, as the
    // law's empty plans.json said.
    let site = tehas_ports::fake::World::new();
    let world = site.ticket(7, |t| t.title("Faster search").text("Make it fast."));
    let (w, served) = served_turns(&world, "plan-turns", None);
    w.t_plan(7, json!({"turns": 0, "running": true}));
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(
        w.changes(
            7,
            &[
                Off(Mark::Act(Act::Plan)),
                Off(Mark::State(State::Planning)),
                On(Mark::State(State::NeedsPerson))
            ]
        ),
        "{:?}",
        w.writes_of(7)
    );
    assert!(
        said_of(&world, 7)
            .iter()
            .any(|b| b.contains("could not start")),
        "{:?}",
        said_of(&world, 7)
    );
    assert_eq!(w.rec_open(), "none");
    assert_eq!(w.plan_calls(), "");
    no_pinned_tool_ran(&w);
}

#[test]
fn a_first_turn_that_fails_parks_the_issue_and_leaves_no_session_open() {
    let world = to_plan_site();
    let (w, served) = served_turns(&world, "plan-turns", None);
    w.touch("plan-fails");
    let r = w.poll();
    drop(served);
    assert!(
        w.changes(
            7,
            &[
                Off(Mark::State(State::Planning)),
                On(Mark::State(State::NeedsPerson))
            ]
        ),
        "{:?}\n{}",
        w.writes_of(7),
        r.out
    );
    assert!(
        said_of(&world, 7)
            .iter()
            .any(|b| b.contains("could not start")),
        "{:?}",
        said_of(&world, 7)
    );
    assert_eq!(w.rec_open(), "none");
    assert!(!keep7(&w, &world).exists());
    no_pinned_tool_ran(&w);
}

/// The whole way of a text edited while its plan was made: the plan is not
/// written, the note says which label brings one, and with that label set the
/// next session plans the edited text and writes over it.
#[test]
fn an_edited_text_gets_its_plan_by_the_label_the_note_names() {
    const MINE: &str = "Make it fast. And keep it small.";
    let world = to_plan_site();
    let key = TicketKey::Number(std::num::NonZeroU64::new(7).unwrap());
    let (site, on) = (world.clone(), key.clone());
    let edited =
        Faulty::new(FakeSite::new(&world)).when(Op::Tickets(TicketsOp::Mark), 1, move |_| {
            site.edit_elsewhere(&on, MINE, "alice");
        });
    let (w, served) = served_on(&world, "plan-turns", Arc::new(edited));
    w.fx_json(
        "plan-result.json",
        &json!({"session": "abc-123", "text": "This issue now holds the plan.", "question": null,
            "update": {"title": "feat: search is fast",
                "body": "## Outcome\n\nThe p95 is under 100 ms.\n\nThe gate is green."}}),
    );
    let r = w.poll();
    drop(served);
    assert!(patched_of(&world, 7).is_empty(), "{}", r.out);
    let notes = said_of(&world, 7);
    assert!(
        notes.iter().any(|b| b.contains(&format!(
            "apply the label `{}` to this issue",
            common::PLAN_MARK
        ))),
        "{notes:?}\n{}",
        r.out
    );
    assert_eq!(w.rec_open(), "none", "{}", r.out);

    // Alice reads it and sets the label.
    let world = to_plan_site();
    world.edit_elsewhere(&key, MINE, "alice");
    let served = re_serve(&w, &world);
    let r = w.poll();
    drop(served);
    assert!(w.rec_brief().contains(MINE), "{}\n{}", w.rec_brief(), r.out);
    let wrote = patched_of(&world, 7);
    assert_eq!(wrote.len(), 1, "{}", r.out);
    assert_eq!(wrote[0].title.as_deref(), Some("feat: search is fast"));
}

// The session ends, but stays readable until the next tehas:plan of the
// issue, so the archive of a turn that made no session is not the line of
// history alone.
#[test]
fn a_first_turn_that_fails_leaves_its_ended_session_readable_for_an_export() {
    let world = to_plan_site();
    let (w, served) = served_turns(&world, "plan-turns", None);
    w.touch("plan-fails");
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        v(&jq(
            ".planning | [.session, .turns, .running, (.ended_at | type), .brief != null]",
            &w.row(&["plan-show", "7"]).to_string()
        )),
        v(r#"[null,1,false,"number",true]"#)
    );
    assert_eq!(
        v(&jq(
            "[.rows[] | [.turn, .outcome, .rc]]",
            &w.row(&["history-show", "7", "--kind", "plan"]).to_string()
        )),
        v(r#"[[1,"failed",2]]"#)
    );
    no_pinned_tool_ran(&w);
}

#[test]
fn a_turn_of_a_session_that_went_on_keeps_the_session_open_on_record() {
    let world = to_plan_site();
    let (w, served) = served_turns(&world, "plan-turns", None);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.rec()["session"], json!("abc-123"));
    assert_eq!(w.rec_open(), "open");
    no_pinned_tool_ran(&w);
}

/// A first turn that fails once its session exists.
fn first_turn_fails_with_a_session(w: &World, served: tehas_adapter_api::serve::Served) {
    w.fx("plan-fails", "{\"session\":\"abc-123\"}\n");
    let _ = w.poll();
    drop(served);
}

#[test]
fn a_first_turn_that_fails_after_its_session_came_into_being_keeps_the_session() {
    let world = to_plan_site();
    let (w, served) = served_turns(&world, "plan-turns", None);
    w.fx("plan-fails", "{\"session\":\"abc-123\"}\n");
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    let said = said_of(&world, 7).join("\n");
    has(
        &said,
        "This planning turn did not finish: it exited with status 2.",
    );
    has(&said, "Reply in a comment to run the turn again");
    lacks(&said, "could not start");
    assert!(
        w.changes(
            7,
            &[
                Off(Mark::State(State::Planning)),
                On(Mark::State(State::Question)),
                On(Mark::State(State::NeedsPerson))
            ]
        ),
        "{:?}",
        w.writes_of(7)
    );
    let mut rec = rec_jq(&w, "del(.startedAt)");
    let comment = rec.as_object_mut().unwrap().remove("comment").unwrap();
    assert_eq!(
        rec,
        json!({"session": "abc-123", "turns": 1, "options": [], "pending": false, "failed": true,
            "running": false, "by": "alice", "label": "tehas:plan", "answers": []})
    );
    // The question the poll posted stands on record under the id the site
    // gave it. The served fake answers a written note with an id of its
    // own form; the hook of these laws answers a number, counted as the
    // stub gh counted its comments, so the record holds a comment id.
    assert!(
        comment.as_u64().is_some(),
        "the record names no posted question: {rec}"
    );
    no_pinned_tool_ran(&w);
}

#[test]
fn and_a_reply_runs_the_turn_again_in_that_session() {
    let world = to_plan_site();
    let (w, served) = served_turns(&world, "plan-turns", None);
    first_turn_fails_with_a_session(&w, served);
    w.clear_calls();
    w.rm_fx("plan-fails");
    // The site as the failed turn leaves it: #7 asks its cut-off question
    // under the id the record holds it, the end box below it, and the
    // operator has replied.
    let now = tehas_core::time::now();
    // The ids the first round's hook answered for the notes it posted: the
    // record holds no comment of its own to name them by.
    let (asked, reply) = (5003u64, 5004u64);
    let world2 = tehas_ports::fake::World::new().ticket(7, |t| {
        t.title("Faster search")
            .text("Make it fast.")
            .mark(Mark::State(State::Question))
            .mark(Mark::State(State::NeedsPerson))
            .note(
                asked,
                "tehas-bot",
                At::new(now - 120),
                "This planning turn did not finish.\n\n- [ ] End this planning session\n\n<!-- tehas:question kind=plan issue=7 turn=1 -->",
            )
            .note(reply, "alice", At::new(now - 60), "go on")
    });
    let served = re_serve(&w, &world2);
    let _ = w.poll();
    drop(served);
    has(
        &w.plan_calls(),
        &format!("{} --comment {reply}", turn_line(&w, &world2)),
    );
    let answer = fs::read_to_string(keep7(&w, &world2).join("answer.md")).unwrap_or_default();
    assert_eq!(
        answer.trim_end_matches('\n'),
        "The operator replied on the issue:\n\ngo on"
    );
    no_pinned_tool_ran(&w);
}

#[test]
fn a_turn_refused_behind_another_one_says_so_at_every_poll_and_counts_nothing() {
    let world = question_site(1);
    let (w, served) = served_turns(&world, "plan-turns", None);
    planning(&w);
    w.t_plan(
        7,
        json!({"turns": 1, "options": ["Adopt all", "Change some"], "running": true}),
    );
    let beside = |ext: &str| beside(&w, ext);
    let left = "fake-plan\x007\x00--session\x00abc-123\x00--answer\x00/a\x00";
    std::fs::write(beside(".refused"), left).unwrap();
    // The other turn hangs: its lock stays held from poll to poll.
    let lock = std::fs::File::create(beside(".lock")).unwrap();
    std::fs::write(beside(".lock"), "2026-12-24T09:56:54Z\n").unwrap();
    lock.try_lock().unwrap();
    let seen = || {
        let rows = w.row(&["history-show", "7", "--kind", "plan"])["rows"].clone();
        (w.rec(), rows, said_of(&world, 7), w.writes_of(7).len())
    };
    let before = seen();
    for poll in 1..=3 {
        let r = w.poll();
        assert_eq!(r.rc, 0, "{}", r.out);
        assert!(
            r.out.contains("planning #7 waits: its own turn stands behind another planning turn of the issue, which holds the lock since 2026-12-24T09:56:54Z"),
            "poll {poll}: {}",
            r.out
        );
        assert_eq!(seen(), before, "poll {poll}");
        assert_eq!(w.plan_calls(), "");
        assert_eq!(std::fs::read_to_string(beside(".refused")).unwrap(), left);
    }
    drop(served);
}

/// How issue 7's turn waits.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Road {
    First,
    Answer,
    Refine,
    Behind,
    RefusedAgain,
    NotStarted,
}

/// #7 as `road` needs it on the site.
fn waiting_site(road: Road) -> tehas_ports::fake::World {
    match road {
        Road::First => to_plan_site(),
        Road::Answer => question_site(1),
        Road::Refine => tehas_ports::fake::World::new().ticket(7, |t| {
            t.title("Faster search")
                .text(PARKED_TEXT)
                .seeded(common::approved_event())
                .seeded(common::taken_event())
                .mark(Mark::State(State::NeedsPerson))
                .mark(Mark::State(State::Question))
                .note(
                    4001,
                    "tehas-bot",
                    At::new(tehas_core::time::now() - 60),
                    &common::park_body(&[" ", " "]),
                )
        }),
        _ => tehas_ports::fake::World::new().ticket(7, |t| {
            t.title("Faster search")
                .text("Make it fast.")
                .mark(Mark::State(State::Planning))
        }),
    }
}

const PARKED_TEXT: &str = "Make it good.";

/// #7's turn as `road` leaves it on record.
fn waiting_record(w: &World, road: Road) {
    match road {
        Road::First => {}
        Road::Answer => planning(w),
        Road::Refine => {
            use sha2::Digest as _;
            let sum = format!("{:x}", sha2::Sha256::digest(PARKED_TEXT.as_bytes()));
            w.t_approve(7, "alice", "approved", 1_700_000_001, &["--body-sha", &sum]);
            w.t_started(7, None, &[]);
            let ended = w.sh(
                "flock -w 5 \"$T_CYCLES/7.lock\" \"$T/store-bin\" cycle-end 7 --attempt 1 --status parked \
                 --cap intent-park --park-reason underspecified --parked",
            );
            assert_eq!(ended.rc, 0, "{}", ended.out);
            w.t_park(7, "intent-park", "4001", &[]);
        }
        _ => {
            w.t_plan(
                7,
                json!({"turns": 1, "options": ["Adopt all", "Change some"], "running": true}),
            );
            fs::write(beside(w, ".refused"), LEFT).unwrap();
        }
    }
}

const LEFT: &str = "fake-plan\x007\x00--session\x00abc-123\x00--answer\x00/a\x00";

fn beside(w: &World, ext: &str) -> PathBuf {
    let mut p = w.record().into_os_string();
    p.push(ext);
    PathBuf::from(p)
}

/// The law, over every road on which a turn of #7 waits: at each poll its line
/// is said, the planning turn of #9 and the cycle of #8 start, and once
/// nothing holds #7 its turn runs, once.
#[test]
fn a_turn_that_waits_never_ends_the_poll_for_the_other_issues() {
    for road in [
        Road::First,
        Road::Answer,
        Road::Refine,
        Road::Behind,
        Road::RefusedAgain,
        Road::NotStarted,
    ] {
        let site = waiting_site(road);
        let (ready, plan) = (common::ready_mark(&site), common::plan_mark(&site));
        let at = tehas_core::time::now() - 60;
        let ask_8 = common::credited_mark(&site, ready.clone(), "alice", at, common::READY_PIN);
        let ask_9 = common::credited_mark(&site, plan.clone(), "alice", at, PLAN_PIN);
        let site = site
            .ticket(8, |t| {
                t.title("Another")
                    .text(&common::with_spec("Do it."))
                    .mark(ready)
                    .seeded(ask_8)
            })
            .ticket(9, |t| {
                t.title("A third").text("Plan it.").mark(plan).seeded(ask_9)
            });
        common::ready_known(&site);
        let (w, served) = served_turns(&site, "plan-turns", None);
        let pins = [
            (common::READY_MARK, common::READY_PIN),
            (tehas_core::label_pins::GRANTING[1], PLAN_PIN),
        ];
        pins_saved(&w, &pins);
        waiting_record(&w, road);
        let lock = File::create(beside(&w, ".lock")).unwrap();
        let line = match road {
            Road::First | Road::Answer | Road::Refine => {
                "planning #7 waits: a turn run by hand holds its lock"
            }
            Road::Behind | Road::RefusedAgain => {
                "planning #7 waits: its own turn stands behind another planning turn of the issue"
            }
            Road::NotStarted => "could not start the planning turn of #7 that waits",
        };
        match road {
            Road::RefusedAgain | Road::NotStarted => {
                let start = w.t().join("start-held");
                let held = match road {
                    Road::NotStarted => "exit 1".to_string(),
                    _ => format!(
                        "printf '{LEFT}' >'{}'; exit 0",
                        beside(&w, ".refused").display()
                    )
                    .replace('\0', "\\0"),
                };
                tehas_core::testing::write_exe(
                    &start,
                    format!("#!/bin/bash\nif [ \"$1\" = 7 ] && [ ! -e \"$T/fx/letgo\" ]; then {held}; fi\nexec fake-plan-start \"$@\"\n"),
                )
                .unwrap();
                w.env("TEHAS_PLAN_START_CMD", &start.to_string_lossy());
            }
            _ => lock.try_lock().unwrap(),
        }
        let turns = |n: u64| {
            let begins = format!("{n} --out ");
            w.plan_calls()
                .lines()
                .filter(|l| l.starts_with(&begins))
                .count()
        };
        let mut out = String::new();
        for poll in 1..=4 {
            let r = w.poll();
            assert_eq!(r.rc, 0, "{road:?}: {}", r.out);
            // The rule of the refines comes after the one that plans #9, whose
            // start ends the first poll.
            let said = r.out.contains(line) || (road == Road::Refine && poll == 1);
            assert!(said, "{road:?}, poll {poll}: {}", r.out);
            out += &r.out;
        }
        assert_eq!(turns(9), 1, "{road:?}: {out}");
        assert_eq!(w.started(), "8 ", "{road:?}: {out}");
        assert_eq!(turns(7), 0, "{road:?}: {out}");
        lock.unlock().unwrap();
        w.touch("letgo");
        let mut out = String::new();
        for _ in 0..3 {
            out += &w.poll().out;
        }
        assert_eq!(turns(7), 1, "{road:?}: {out}");
        drop(served);
    }
}

/// A turn that waited is held by what holds an answer's, and says so.
#[test]
fn a_waiting_turn_does_not_start_under_an_expired_limit() {
    let site = waiting_site(Road::Behind);
    common::ready_known(&site);
    let (w, served) = served_turns(&site, "plan-turns", None);
    pins_saved(&w, &[(common::READY_MARK, common::READY_PIN)]);
    waiting_record(&w, Road::Behind);
    w.limit(3, true, "2020-01-01T00:00:00Z", "");
    let r = w.poll();
    assert_eq!(w.plan_calls(), "", "{}", r.out);
    has(
        &r.out,
        "planning #7 waits: its own turn has not run yet, and now the limit holds every start",
    );
    assert!(beside(&w, ".refused").exists());
    w.limit(3, true, "", "");
    let r = w.poll();
    drop(served);
    has(&w.plan_calls(), "7 --out ");
    assert!(!beside(&w, ".refused").exists(), "{}", r.out);
}

/// The limit's word on new planning turns holds a session's first turn that
/// waited, and no later one.
#[test]
fn a_waiting_first_turn_does_not_start_while_the_limit_holds_new_ones() {
    for first in [true, false] {
        let site = waiting_site(Road::Behind);
        common::ready_known(&site);
        let (w, served) = served_turns(&site, "plan-turns", None);
        pins_saved(&w, &[(common::READY_MARK, common::READY_PIN)]);
        w.t_plan(7, json!({"turns": i32::from(!first), "running": true}));
        fs::write(beside(&w, ".refused"), LEFT).unwrap();
        w.limit(3, false, "", "");
        let r = w.poll();
        assert_eq!(w.plan_calls().is_empty(), first, "{}", r.out);
        if first {
            has(&r.out, "planning #7 waits: its own turn has not run yet, and now the limit holds new planning turns");
            w.limit(3, true, "", "");
            w.poll();
            has(&w.plan_calls(), "7 --out ");
        }
        drop(served);
    }
}

/// A turn that waited behind another one runs with no act of a person. Once
/// the ready label was taken off, or a comment held the issue, since the
/// session's last act, it runs no more: its session ends, said once, and the
/// planning label comes off. What came before that act changes nothing, and
/// while the comments were not read the turn waits.
#[test]
fn a_waiting_turn_ends_once_a_removal_or_a_hold_came_after_it() {
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Came {
        Removal,
        Hold,
        Unread,
    }
    let ready = Mark::Act(tehas_ports::Act::Approve);
    for (came, before) in [
        (Came::Removal, false),
        (Came::Removal, true),
        (Came::Hold, false),
        (Came::Hold, true),
        (Came::Unread, false),
    ] {
        let now = tehas_core::time::now();
        let at = if before { now - 1000 } else { now - 100 };
        let clock = tehas_ports::fake::Clock::new(At::new(at));
        let site = waiting_site(Road::Behind).on_clock(clock.clone());
        let mut off = common::credited_mark(&site, ready.clone(), "alice", at, common::READY_PIN);
        off.what = tehas_ports::Happened::Unmarked(ready.clone());
        let alice = common::credited(&site, "alice");
        let site = match came {
            Came::Removal => site.ticket(7, |t| t.seeded(off)),
            Came::Hold => {
                let hold = format!("<!-- {} by=alice -->", tehas_core::issue_hold::HOLD);
                site.blueprint(7, |b| b.comment_as(alice, &hold))
            }
            Came::Unread => {
                site.fail_comments(7);
                site
            }
        };
        let site = site.ticket(8, |t| {
            let t = t.title("Another").mark(ready.clone());
            t.closed(tehas_ports::CloseReason::Done)
        });
        clock.set(At::new(now));
        let (w, served) = served_turns(&site, "plan-turns", None);
        pins_saved(&w, &[(common::READY_MARK, common::READY_PIN)]);
        w.env_always("TEHAS_MANAGER_NAME", "industry");
        let begun = tehas_core::time::iso(now - 500);
        w.t_plan(
            7,
            json!({"turns": 1, "options": ["Adopt all"], "running": true, "startedAt": begun}),
        );
        fs::write(beside(&w, ".refused"), LEFT).unwrap();
        let first = w.poll().out;
        let second = w.poll().out;
        drop(served);
        let out = format!("{came:?} {before}: {first}{second}");
        assert_eq!(w.plan_calls().contains("7 --out "), before, "{out}");
        let ended = !before && came != Came::Unread;
        assert_eq!(
            out.matches("planning #7 ended: ").count(),
            usize::from(ended),
            "{out}"
        );
        assert_eq!(w.rec_open() == "none", ended, "{out}");
        // A turn that ran takes the mark off as it asks its question.
        let off = w.off(7, Mark::State(State::Planning));
        assert_eq!(off, ended || before, "{out}");
        if came == Came::Unread {
            has(&out, "whether its approval still stands could not be read");
        }
    }
}
