//! The planning session on the state store: what survives a turn (B8), which
//! question an answer counts in (F5), an open session holding its issue out
//! of other work (A13), a session replaced (B4), and a store that does not
//! answer (D2). The answers of the site are the ports' fake, served as the
//! operator's site.

// The laws here serve the fake through `Numbered`, so the shared
// `served_world` of the harness is unused in this one binary; the shared
// module carries the one allowance for it.
mod common;

use common::Part::On;
use common::*;
use serde_json::{json, Value};
use std::fs::{self, OpenOptions};
use std::path::Path;
use tehas_adapter_api::serve::Served;
use tehas_core::home::Home;
use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp};
use tehas_ports::{Mark, State};

fn v(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

/// The id a made note answers with: the gh stub's 4002. The fake names a
/// made note `comment-N`, which no number is; the poll keeps a question
/// as posted only when the id of its comment reads as one, so the laws
/// here answer as a site that numbers its comments does. Only the id of a
/// made note changes: every other read and write answers as the fake.
const POSTED_ID: &str = "4002";

/// The site with the writes handle answering a made note by [`POSTED_ID`].
struct Numbered {
    inner: std::sync::Arc<dyn tehas_ports::Site>,
}

impl tehas_ports::Site for Numbered {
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
        Ok(Box::new(NumberedWrites {
            inner: self.inner.ticket_writes(by, caller)?,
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
    fn mark_name(&self, mark: &tehas_ports::Mark) -> String {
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
        std::sync::Arc::new(Self {
            inner: self.inner.until(until),
        })
    }
}

/// The writes handle with `note` answering by [`POSTED_ID`]; every other
/// write forwards as the fake writes it.
struct NumberedWrites {
    inner: Box<dyn tehas_ports::TicketWrites + Send>,
}

impl tehas_ports::Reports for NumberedWrites {
    fn take_reports(&mut self) -> tehas_ports::Got<Vec<tehas_ports::Report>> {
        self.inner.take_reports()
    }
}

impl tehas_ports::Cites for NumberedWrites {
    fn cite(&self, what: &tehas_ports::Cite) -> String {
        self.inner.cite(what)
    }
    fn link(&self, what: &tehas_ports::Cite) -> Option<tehas_ports::WebLink> {
        self.inner.link(what)
    }
}

impl tehas_ports::Tickets for NumberedWrites {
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
        key: &tehas_ports::TicketKey,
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
        keys: &[tehas_ports::TicketKey],
    ) -> Vec<(
        tehas_ports::TicketKey,
        tehas_ports::Got<tehas_ports::TicketDigest>,
    )> {
        self.inner.several(keys)
    }
    fn several_with_closers(
        &mut self,
        keys: &[tehas_ports::TicketKey],
    ) -> Vec<(
        tehas_ports::TicketKey,
        tehas_ports::Got<tehas_ports::WithCloser>,
    )> {
        self.inner.several_with_closers(keys)
    }
    fn history(
        &mut self,
        key: &tehas_ports::TicketKey,
        window: tehas_ports::Window,
        only: Option<&[tehas_ports::HappenedKind]>,
    ) -> tehas_ports::Got<tehas_ports::Took<tehas_ports::TicketEvent>> {
        self.inner.history(key, window, only)
    }
    fn notes(
        &mut self,
        key: &tehas_ports::TicketKey,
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
        key: &tehas_ports::TicketKey,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::Blocker>> {
        self.inner.blockers(key)
    }
    fn parts(
        &mut self,
        key: &tehas_ports::TicketKey,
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
        mark: &tehas_ports::Mark,
        kind: &tehas_ports::MarkerKind,
        key: &tehas_ports::MarkerKey,
        open: Option<bool>,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::TicketKey>> {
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

impl tehas_ports::TicketWrites for NumberedWrites {
    fn apply(
        &mut self,
        key: &tehas_ports::TicketKey,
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
    fn mark(&mut self, key: &tehas_ports::TicketKey, mark: &tehas_ports::Mark) -> tehas_ports::Did {
        self.inner.mark(key, mark)
    }
    fn unmark(
        &mut self,
        key: &tehas_ports::TicketKey,
        mark: &tehas_ports::Mark,
    ) -> tehas_ports::Did {
        self.inner.unmark(key, mark)
    }
    fn close(
        &mut self,
        key: &tehas_ports::TicketKey,
        reason: &tehas_ports::CloseReason,
    ) -> tehas_ports::Did {
        self.inner.close(key, reason)
    }
    fn note(
        &mut self,
        key: &tehas_ports::TicketKey,
        body: &str,
        markers: &[tehas_ports::Marker],
    ) -> tehas_ports::Got<tehas_ports::Posted<tehas_ports::CommentId>> {
        self.inner
            .note(key, body, markers)
            .map(|p| tehas_ports::Posted::new(tehas_ports::CommentId::new(POSTED_ID), p.link))
    }
    fn file(
        &mut self,
        new: &tehas_ports::NewTicket,
    ) -> tehas_ports::Got<tehas_ports::Posted<tehas_ports::TicketKey>> {
        self.inner.file(new)
    }
    #[allow(clippy::type_complexity)]
    fn edit(
        &mut self,
        key: &tehas_ports::TicketKey,
        title: Option<&str>,
        text: Option<&str>,
        markers: &tehas_ports::MarkerEdit,
        since: &tehas_ports::Revision,
    ) -> tehas_ports::Got<tehas_ports::WebLink> {
        self.inner.edit(key, title, text, markers, since)
    }
    fn set_kind(
        &mut self,
        key: &tehas_ports::TicketKey,
        kind: Option<&tehas_ports::Kind>,
    ) -> tehas_ports::Did {
        self.inner.set_kind(key, kind)
    }
    fn wait_on(
        &mut self,
        key: &tehas_ports::TicketKey,
        on: &tehas_ports::Item,
    ) -> tehas_ports::Did {
        self.inner.wait_on(key, on)
    }
    fn stop_waiting(
        &mut self,
        key: &tehas_ports::TicketKey,
        on: &tehas_ports::Item,
    ) -> tehas_ports::Did {
        self.inner.stop_waiting(key, on)
    }
    fn assign(
        &mut self,
        key: &tehas_ports::TicketKey,
        who: &tehas_ports::AccountId,
    ) -> tehas_ports::Did {
        self.inner.assign(key, who)
    }
    fn add_part(
        &mut self,
        parent: &tehas_ports::TicketKey,
        child: &tehas_ports::TicketKey,
    ) -> tehas_ports::Did {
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
        key: &tehas_ports::TicketKey,
        target: Option<&tehas_ports::TargetId>,
    ) -> tehas_ports::Did {
        self.inner.set_target(key, target)
    }
}

/// `filter` of #7's session on record, through jq.
fn rec_jq(w: &World, filter: &str) -> Value {
    v(&jq(filter, &w.rec().to_string()))
}

/// `filter` of what a read verb of the store answers, through jq.
fn row_jq(w: &World, args: &[&str], filter: &str) -> Value {
    v(&jq(filter, &w.row(args).to_string()))
}

fn known(w: &World) -> Value {
    let q = w.row(&["question-known", "7", "--id", "4001"]);
    json!([q["known"], q["answered"]])
}

/// The files under `dir`, at any depth, whose names pass `pick`.
fn found(dir: &Path, pick: &dyn Fn(&str) -> bool) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|e| {
            let p = e.path();
            usize::from(pick(&e.file_name().to_string_lossy()))
                + if p.is_dir() { found(&p, pick) } else { 0 }
        })
        .sum()
}

/// The real store again, on the same database.
fn store_back(w: &World) {
    let _ = fs::remove_file(w.t().join("store-answers"));
}

fn record_file(w: &World, ext: &str) -> std::path::PathBuf {
    let mut p = w.record().into_os_string();
    p.push(ext);
    p.into()
}

fn answer_line(w: &World) -> String {
    format!(
        "--session abc-123 --answer {}/answer.md",
        w.keep().display()
    )
}

/// The words of a note the served fake took on issue 7, markers beside them.
fn said(site: &tehas_ports::fake::World, text: &str) -> usize {
    said_of(site, 7).iter().filter(|b| b.contains(text)).count()
}

/// The notes the site took on issue 7 from the `from`-th write on, each with
/// its markers, as `said_of` gives them.
fn said_since(site: &tehas_ports::fake::World, from: usize) -> Vec<String> {
    use tehas_ports::{Body, Write};
    let key = tehas_ports::TicketKey::Number(std::num::NonZeroU64::new(7).unwrap());
    site.wrote()
        .into_iter()
        .skip(from)
        .filter_map(|entry| match entry.what {
            Write::TicketNote {
                ticket,
                body,
                markers,
            } if ticket == key => {
                let mut out = match body {
                    Body::Text(t) => t,
                    Body::Summed(_) => String::new(),
                };
                for m in markers {
                    out.push_str(&format!(
                        "\n<!-- {} -->",
                        table_marker_text(&m).unwrap_or_else(|| tehas_ports::fake::marker_text(&m))
                    ));
                }
                Some(out)
            }
            _ => None,
        })
        .collect()
}

/// How many notes naming `turn` the site took from the `from`-th write on.
fn posted_turn(site: &tehas_ports::fake::World, turn: u64, from: usize) -> usize {
    let mark = format!("tehas:question kind=plan issue=7 turn={turn}");
    said_since(site, from)
        .iter()
        .filter(|b| b.contains(&mark))
        .count()
}

/// How many notes holding `text` the site took from the `from`-th write on.
fn said_new(site: &tehas_ports::fake::World, text: &str, from: usize) -> usize {
    said_since(site, from)
        .iter()
        .filter(|b| b.contains(text))
        .count()
}

/// How many writes the site holds now: the mark for counting what a later
/// poll added.
fn writes(site: &tehas_ports::fake::World) -> usize {
    site.wrote().len()
}

/// #7's open session after one turn, as `planning` left it.
fn planning_record() -> Value {
    json!({"session": "abc-123", "turns": 1, "options": ["Adopt all", "Change some"],
        "pending": false, "failed": false, "comment": 4001})
}

/// A note the site holds: its id, its author, its time and its body.
type Note = (u64, String, i64, String);

/// The question comment of `turn`, unticked, with `extra` above its boxes,
/// and one reply of alice naming each word of `words` after it.
fn asked(turn: u64, extra: &str, words: &[&str]) -> Vec<Note> {
    let now = tehas_core::time::now();
    let mut v = vec![(
        4001u64,
        "tehas-bot".to_string(),
        now - 60,
        plan_body(" ", " ", " ", turn, extra),
    )];
    for (i, word) in words.iter().enumerate() {
        v.push((
            4002 + i as u64,
            "alice".to_string(),
            now - 30 + i as i64,
            word.to_string(),
        ));
    }
    v
}

/// Issue 7 as the site's asking issue: it carries the question mark, `notes`
/// are its comments, and its text is the brief's issue.
fn asking_world(notes: &[Note]) -> tehas_ports::fake::World {
    let site = tehas_ports::fake::World::new().named("acme/widget");
    site.ticket(7, |t| {
        let mut t = t
            .title("Faster search")
            .text("Make it fast.")
            .mark(Mark::State(State::Question));
        for (id, who, at, body) in notes {
            t = t.note(*id, who, tehas_ports::At::new(*at), body);
        }
        t
    })
}

/// `asking_world` served, with the bot known by its login and the planning
/// pins saved.
fn wire(name: &str, world: &tehas_ports::fake::World) -> (World, Served) {
    served_faulty(name, world, &[])
}

/// The asking world served with the record of `planning` on the store: the
/// whole planning state a turn answers to.
fn planning(name: &str, notes: &[Note]) -> (World, Served, tehas_ports::fake::World) {
    let world = asking_world(notes);
    let (w, served) = wire(name, &world);
    w.t_plan(7, planning_record());
    (w, served, world)
}

/// `served_world` with the site refusing each named write after the first
/// `after` of its kind. A second served round over `common::re_serve`
/// answers with no fault.
fn served_faulty(
    name: &str,
    world: &tehas_ports::fake::World,
    faults: &[(Op, Fault, u32)],
) -> (World, Served) {
    let mut site = Faulty::new(FakeSite::new(world));
    for (op, fault, after) in faults {
        site = site.on(*op, *fault).after(*after);
    }
    let site: std::sync::Arc<dyn tehas_ports::Site> = std::sync::Arc::new(Numbered {
        inner: std::sync::Arc::new(CleanIds::new(std::sync::Arc::new(site))),
    });
    let served = tehas_adapter_api::serve::Served::temp(site).expect("the sockets bind");
    let w = World::new(name);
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
    let repo = world.project().as_str().to_string();
    let origin = format!("https://example.test/{repo}.git");
    let config = w.checkout().join(".git/config");
    let text = fs::read_to_string(&config).unwrap();
    let upstream = w.upstream().display().to_string();
    assert!(text.contains(&upstream), "{text}");
    fs::write(&config, text.replace(&upstream, &origin)).unwrap();
    let lines = slot_lines(world, &w);
    let words: Vec<&str> = lines.iter().map(String::as_str).collect();
    w.slots(1, &words);
    bot_by_login(&w);
    pins_saved(&w, &[("tehas:plan", PLAN_PIN), ("tehas:ready", READY_PIN)]);
    (w, served)
}

#[test]
fn b8_the_brief_the_session_and_what_it_filed_survive_a_failed_turn() {
    let (w, served, site) = planning("plan-store", &asked(1, "", &["2"]));
    w.t_plan(
        7,
        json!({"turns": 1, "options": ["Adopt all", "Change some"], "comment": 4001,
            "filed": ["41=https://fake.test/acme/widget/t/41"]}),
    );
    w.fx("plan-fails", "{\"session\":\"abc-123\"}\n");
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &said_of(&site, 7).join("\n"),
        "This planning turn did not finish",
    );
    assert_eq!(
        rec_jq(&w, "[.session, .turns, .failed, .filed]"),
        json!(["abc-123", 2, true, ["https://fake.test/acme/widget/t/41"]])
    );
    assert_eq!(w.rec_brief().lines().next(), Some("# Faster search"));
    assert_eq!(
        row_jq(
            &w,
            &["history-show", "7", "--kind", "plan"],
            ".rows[-1] | [.turn, .outcome, .rc, .session]"
        ),
        json!([2, "failed", 2, "abc-123"])
    );
    no_pinned_tool_ran(&w);
}

#[test]
fn b8_a_turn_that_exits_0_with_no_session_in_its_outcome_is_a_failed_turn_of_the_session_on_record()
{
    let (w, served, site) = planning("plan-store", &asked(1, "", &["2"]));
    w.fx(
        "plan-result.json",
        "{\"text\":\"Two ways.\",\"question\":null}\n",
    );
    w.poll();
    drop(served);
    has(
        &said_of(&site, 7).join("\n"),
        "This planning turn did not finish: it exited with status 0.",
    );
    assert_eq!(
        rec_jq(&w, "[.session, .turns, .failed, .running, .options]"),
        json!(["abc-123", 2, true, false, []])
    );
    assert_eq!(w.rec_open(), "open");
    no_pinned_tool_ran(&w);
}

#[test]
fn b8_a_session_pi_rukas_lost_ends_with_outcome_lost_and_stays_open_until_its_labels_come_off() {
    let world = asking_world(&asked(1, "", &["1"]));
    // The marks of the session come off only when it closes: the unmarks
    // a turn beginning makes, before removing the session's own marks,
    // still pass.
    let (w, served) = served_faulty(
        "plan-store",
        &world,
        &[(Op::Tickets(TicketsOp::Unmark), Fault::Forbidden, 4)],
    );
    w.t_plan(7, planning_record());
    w.fx("plan-fails", "{\"session\":\"abc-123\",\"lost\":true}\n");
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    let history = ["history-show", "7", "--kind", "plan"];
    assert_eq!(
        row_jq(&w, &history, ".rows[-1] | [.turn, .outcome]"),
        json!([2, "lost"])
    );
    assert_eq!(rec_jq(&w, "[.lost, .running]"), json!([true, true]));
    assert_eq!(w.rec_open(), "open");
    assert_eq!(said(&world, "pi-rukas has no record of it on"), 0);
    // The marks come off now: the second round's site answers with no fault.
    let served = common::re_serve(&w, &world);
    w.clear_calls();
    w.rm_fx("plan-fails");
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &said_of(&world, 7).join("\n"),
        "pi-rukas has no record of it on",
    );
    assert_eq!(w.rec_open(), "none");
    // One end on record for the one turn.
    assert_eq!(
        row_jq(&w, &history, "[.rows[] | select(.turn == 2)] | length"),
        json!(1)
    );
    no_pinned_tool_ran(&w);
}

#[test]
fn b8_a_lost_session_whose_close_the_store_would_not_take_is_said_once_by_the_poll_that_closes_it()
{
    let (w, served, site) = planning("plan-store", &asked(1, "", &["1"]));
    w.fx("plan-fails", "{\"session\":\"abc-123\",\"lost\":true}\n");
    w.store_refuses(
        "plan-end 7 --close",
        1,
        "store: busy #7: the database is locked",
    );
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(said(&site, "pi-rukas has no record of it on"), 0);
    assert_eq!(w.rec_open(), "open");
    let mut n = 0;
    for _ in 0..2 {
        store_back(&w);
        w.clear_calls();
        w.rm_fx("plan-fails");
        let before = writes(&site);
        let r = w.poll();
        assert_eq!(r.rc, 0, "{}", r.out);
        n += said_new(&site, "pi-rukas has no record of it on", before);
    }
    drop(served);
    assert_eq!(n, 1);
    assert_eq!(w.rec_open(), "none");
    no_pinned_tool_ran(&w);
}

#[test]
fn f5_once_a_turn_begins_the_question_it_answered_is_answered_on_record_and_a_tick_in_it_runs_no_second_turn(
) {
    let (w, served, _site) = planning("plan-store", &asked(1, "", &["2"]));
    w.fx("plan-runs", "7\n");
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.plan_calls(), "");
    has(&w.calls("fake-plan-start"), "--session abc-123");
    assert_eq!(known(&w), json!([false, true]));
    w.rm_fx("plan-runs");
    w.clear_calls();
    // The turn is still on record as running: the same tick is read again.
    // The second round's site holds the issue as the first left it on the
    // page: asking, with the question and the reply to it.
    let world2 = asking_world(&asked(1, "", &["2"]));
    let served2 = common::re_serve(&w, &world2);
    assert_eq!(w.rec()["running"], json!(true));
    let lock = OpenOptions::new()
        .create(true)
        .append(true)
        .open(record_file(&w, ".lock"))
        .unwrap();
    lock.try_lock().unwrap();
    let r = w.poll();
    drop(lock);
    drop(served);
    drop(served2);
    assert_eq!(w.calls("fake-plan-start"), "");
    has(
        &r.out,
        "skip #7: the question answered is not the one this session is waiting on",
    );
    assert_eq!(w.rec()["turns"], json!(1));
    no_pinned_tool_ran(&w);
}

#[test]
fn a13_a_turn_running_on_record_is_not_begun_again_by_a_new_tehas_plan_and_the_poll_starts_nothing()
{
    let site = tehas_ports::fake::World::new().named("acme/widget");
    let plan = plan_mark(&site);
    let ready = ready_mark(&site);
    let asked_plan = credited_mark(
        &site,
        plan.clone(),
        "alice",
        tehas_core::time::now() - 120,
        PLAN_PIN,
    );
    let asked_ready = credited_mark(
        &site,
        ready.clone(),
        "alice",
        tehas_core::time::now() - 120,
        READY_PIN,
    );
    // #8 waits ready: the open session of #7 holds its start too.
    let world = site
        .ticket(7, |t| {
            t.title("Faster search")
                .text("Make it fast.")
                .mark(plan)
                .seeded(asked_plan)
        })
        .ticket(8, |t| {
            t.title("Eight")
                .text("More.")
                .mark(ready)
                .seeded(asked_ready)
        });
    // The first turn was cut off, and its issue cannot be handed to a
    // person yet: the site refuses the mark that would do it.
    let (w, served) = served_faulty(
        "plan-store",
        &world,
        &[(Op::Tickets(TicketsOp::Mark), Fault::Forbidden, 0)],
    );
    w.t_plan(7, json!({"turns": 0, "running": true}));
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        "skip #7: its planning session could not begin: store: running",
    );
    assert_eq!(w.plan_calls(), "");
    assert!(
        !w.changes(7, &[On(Mark::State(State::Planning))]),
        "{:?}",
        w.writes_of(7)
    );
    assert_eq!(w.calls("fake-start"), "");
    assert_eq!(w.rec()["running"], json!(true));
    assert_eq!(
        found(&w.home.join("tmp"), &|f| f.starts_with("plan-7.brief.")),
        0
    );
    no_pinned_tool_ran(&w);
}

#[test]
fn a13_open_sessions_that_cannot_be_read_hold_every_start_busy_is_exit_1_a_store_that_cannot_be_used_78(
) {
    for (rc, line) in [
        (1, "store: busy #0: the database is locked"),
        (78, "store: corrupt: the file is not a database"),
    ] {
        let site = tehas_ports::fake::World::new().named("acme/widget");
        let ready = ready_mark(&site);
        let asked = credited_mark(
            &site,
            ready.clone(),
            "alice",
            tehas_core::time::now() - 120,
            READY_PIN,
        );
        let world = site.ticket(7, |t| {
            t.title("Faster search")
                .text("Make it fast.")
                .mark(ready)
                .seeded(asked)
        });
        let (w, served) = wire("plan-store", &world);
        w.store_refuses("plan-show --open", rc, line);
        let r = w.poll();
        drop(served);
        assert_eq!(r.rc, rc, "{}", r.out);
        has(
            &r.out,
            "ERROR: the state store could not list the open planning sessions",
        );
        assert_eq!(w.calls("fake-start"), "");
        // Nothing reached the site: no mark, no note, no edit.
        assert!(world.wrote().is_empty(), "{:?}", world.wrote());
        assert!(patched_of(&world, 7).is_empty(), "the site was edited");
        assert_eq!(w.marks(None), 0);
        no_pinned_tool_ran(&w);
    }
}

/// A session whose issue's history of marks is past what the read holds
/// whole ends on the issue's labels, which carry no question mark: the read
/// that would say when the mark came off is cut (#5657).
#[test]
fn a_session_ends_on_the_labels_of_an_issue_past_the_history_read() {
    let now = tehas_core::time::now();
    let past = 2 * (tehas_ports::ALL_MAX.get() + 1);
    let world = tehas_ports::fake::World::new()
        .named("acme/widget")
        .ticket(7, |t| {
            let mut off = tehas_ports::TicketEvent::new(tehas_ports::Happened::Unmarked(
                Mark::State(State::Question),
            ));
            off.at = Some(tehas_ports::At::new(now - 60));
            t.title("Seven")
                .text(common::WORDS)
                .events(past, tehas_ports::At::new(now - 100_000))
                .seeded(off)
        });
    let (w, served) = wire("plan-store-long", &world);
    w.t_plan(7, planning_record());
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        "the label history of #7 is past what the board's read holds",
    );
    has(
        &r.out,
        "the history of marks of #7 is past what the read holds, so its planning session ends on its labels",
    );
    assert!(
        w.row(&["plan-show", "7"])["planning"]["ended_at"].is_number(),
        "{}",
        r.out
    );
}

#[test]
fn a13_when_the_open_sessions_cannot_be_read_again_after_a_planning_write_no_issue_starts() {
    let site = tehas_ports::fake::World::new().named("acme/widget");
    let ready = ready_mark(&site);
    let asked = credited_mark(
        &site,
        ready.clone(),
        "alice",
        tehas_core::time::now() - 120,
        READY_PIN,
    );
    // #9's session is over: its issue no longer asks, so it carries no
    // question mark; #7 waits ready behind it.
    let world = site
        .ticket(7, |t| {
            t.title("Seven")
                .text(common::WORDS)
                .mark(ready)
                .seeded(asked)
        })
        .ticket(9, |t| {
            let mut off = tehas_ports::TicketEvent::new(tehas_ports::Happened::Unmarked(
                Mark::State(State::Question),
            ));
            off.at = Some(tehas_ports::At::new(tehas_core::time::now() - 60));
            t.title("Nine").text("Was asked.").seeded(off)
        });
    let (w, served) = wire("plan-store", &world);
    w.open_read_fails_again();
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(w.row(&["plan-show", "9"])["planning"]["ended_at"].is_number());
    no_pinned_tool_ran(&w);
}

#[test]
fn the_keep_directory_a_turn_is_given_is_beside_the_workspace_not_in_the_state_directory() {
    let site = tehas_ports::fake::World::new().named("acme/widget");
    let plan = plan_mark(&site);
    let asked = credited_mark(
        &site,
        plan.clone(),
        "alice",
        tehas_core::time::now() - 120,
        PLAN_PIN,
    );
    let world = site.ticket(7, |t| {
        t.title("Faster search")
            .text("Make it fast.")
            .mark(plan)
            .seeded(asked)
    });
    let (w, served) = wire("plan-store", &world);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &w.plan_calls(),
        &format!("--keep {}/work/widget-plan-7.keep ", w.home.display()),
    );
    lacks(&w.plan_calls(), "/state/plan-7.json.keep");
    assert_eq!(
        found(&Home::new(&w.home).state_dir(), &|f| f.ends_with(".keep")),
        0
    );
    no_pinned_tool_ran(&w);
}

#[test]
fn a_later_turn_writes_no_answer_into_a_work_directory_tehas_did_not_make_and_its_record_is_put_back(
) {
    let (w, served, _site) = planning("plan-store", &asked(1, "", &["2"]));
    let work = w.home.join("work");
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).unwrap();
    let r = w.poll();
    assert_eq!(r.rc, 1, "{}", r.out);
    assert_eq!(w.plan_calls(), "");
    has(&r.out, "work exists and was not made by tehas");
    assert!(!w.keep().exists());
    assert_eq!(rec_jq(&w, "[.turns, .running]"), json!([1, false]));
    fs::remove_dir_all(&work).unwrap();
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&w.plan_calls(), &answer_line(&w));
    assert!(work.join(".tehas-workspaces").is_file());
    no_pinned_tool_ran(&w);
}

#[test]
fn b4_a_new_tehas_plan_replaces_a_session_with_its_answers_what_it_filed_and_its_notes() {
    let site = tehas_ports::fake::World::new().named("acme/widget");
    let plan = plan_mark(&site);
    let asked = credited_mark(
        &site,
        plan.clone(),
        "alice",
        tehas_core::time::now() - 120,
        PLAN_PIN,
    );
    // The session waits for an answer nobody has given.
    let world = site.ticket(7, |t| {
        t.title("Faster search")
            .text("Make it fast.")
            .mark(plan)
            .mark(Mark::State(State::Question))
            .note(
                4001,
                "tehas-bot",
                tehas_ports::At::new(tehas_core::time::now() - 60),
                &plan_body(" ", " ", " ", 2, ""),
            )
            .seeded(asked)
    });
    let (w, served) = wire("plan-store", &world);
    w.t_plan(
        7,
        json!({"turns": 2, "options": ["Adopt all"], "comment": 4001,
            "answers": [{"turn": 2, "by": "bob", "millwright": false}],
            "filed": ["41=https://fake.test/acme/widget/t/41"], "held": [4001],
            "millwright_refused": [4003]}),
    );
    assert_eq!(
        rec_jq(
            &w,
            "[.held, .millwright_refused, (.filed | length), (.answers | length)]"
        ),
        json!([[4001], [4003], 1, 1])
    );
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        rec_jq(
            &w,
            "[.turns, .answers, .filed, .held, .millwright_refused, .comment]"
        ),
        json!([1, [], null, null, null, 4002])
    );
    // The new session asked with a question of its own: the site holds a
    // turn-1 question, where the session it replaced waited on turn 2.
    assert_eq!(posted_turn(&world, 1, 0), 1);
    // The question of the session it replaced is off the record.
    assert_eq!(
        w.row(&["question-known", "7", "--id", "4001"])["recorded"],
        json!(false)
    );
    no_pinned_tool_ran(&w);
}

#[test]
fn b4_a_session_ended_and_then_asked_for_again_starts_with_nothing_of_the_old_one() {
    let site = tehas_ports::fake::World::new().named("acme/widget");
    let plan = plan_mark(&site);
    let asked = credited_mark(
        &site,
        plan.clone(),
        "alice",
        tehas_core::time::now() - 120,
        PLAN_PIN,
    );
    let world = site.ticket(7, |t| {
        t.title("Faster search")
            .text("Make it fast.")
            .mark(plan)
            .seeded(asked)
    });
    let (w, served) = wire("plan-store", &world);
    w.t_plan(7, planning_record());
    w.t_plan(
        7,
        json!({"turns": 1, "options": ["Adopt all"], "comment": 4001,
            "filed": ["41=https://fake.test/acme/widget/t/41"]}),
    );
    w.store_ok(&["plan-end", "7", "--close"]);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        rec_jq(&w, "[.turns, .filed, .answers]"),
        json!([1, null, []])
    );
    no_pinned_tool_ran(&w);
}

#[test]
fn d2_an_end_of_a_turn_the_store_will_not_take_keeps_the_exit_status_and_the_next_poll_posts_it_once(
) {
    // The issue asks nothing of its own while the turn waits to be posted.
    let site = tehas_ports::fake::World::new().named("acme/widget");
    let world = site.ticket(7, |t| t.title("Faster search").text("Make it fast."));
    let (w, served) = wire("plan-store", &world);
    w.t_plan(7, planning_record());
    w.t_plan(
        7,
        json!({"turns": 1, "options": ["Adopt all", "Change some"], "running": true}),
    );
    fs::copy(w.fx.join("plan-result.json"), record_file(&w, ".out")).unwrap();
    fs::write(record_file(&w, ".rc"), "0\n").unwrap();
    w.store_refuses(
        "plan-end 7 --turn 2",
        1,
        "store: busy #7: the database is locked",
    );
    let before = writes(&world);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        "WARN: the end of the planning turn of #7 could not be recorded (busy); the next poll tries again",
    );
    assert_eq!(
        fs::read_to_string(record_file(&w, ".rc"))
            .unwrap_or_default()
            .trim_end(),
        "0"
    );
    assert_eq!(posted_turn(&world, 2, before), 0);
    assert_eq!(w.rec()["running"], json!(true));
    store_back(&w);
    w.clear_calls();
    let before = writes(&world);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(posted_turn(&world, 2, before), 1);
    assert!(!record_file(&w, ".rc").exists());
    assert_eq!(
        rec_jq(&w, "[.turns, .running, .pending]"),
        json!([2, false, false])
    );
    // No third post of the same question: the journal stands for the one
    // already sent.
    let before = writes(&world);
    let _r = w.poll();
    drop(served);
    assert_eq!(posted_turn(&world, 2, before), 0);
    no_pinned_tool_ran(&w);
}

#[test]
fn d2_an_answer_whose_turn_the_store_will_not_begin_marks_nothing_and_leaves_the_answer_to_the_next_poll(
) {
    let (w, served, _site) = planning("plan-store", &asked(1, "", &["2"]));
    w.store_refuses("plan-answer 7", 1, "store: busy #7: the database is locked");
    let r = w.poll();
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        "ERROR: could not write the record of #7, not starting a turn (busy)",
    );
    assert_eq!(w.plan_calls(), "");
    assert!(
        !w.changes(7, &[On(Mark::State(State::Planning))]),
        "{:?}",
        w.writes_of(7)
    );
    assert_eq!(
        found(&w.home.join("tmp"), &|f| f.starts_with("plan-answer.")),
        0
    );
    store_back(&w);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&w.plan_calls(), &answer_line(&w));
    no_pinned_tool_ran(&w);
}

// The decision is a fixture case too; this holds what a store that cannot be
// used does to the poll.
#[test]
fn f5_a_question_whose_record_could_not_be_read_is_neither_answered_nor_unticked() {
    let now = tehas_core::time::now();
    let world = asking_world(&[(
        4001,
        "tehas-bot".to_string(),
        now - 60,
        plan_body("x", "x", " ", 1, ""),
    )]);
    let (w, served) = wire("plan-store", &world);
    w.t_plan(7, planning_record());
    w.store_refuses("plan-show 7", 1, "store: busy #7: the database is locked");
    let r = w.poll();
    assert_eq!(w.plan_calls(), "");
    has(
        &r.out,
        "skip #7: its question on record could not be read (busy)",
    );
    // Nothing was written to the site: no mark moved, no text was edited,
    // no note was made.
    assert!(patched_of(&world, 7).is_empty(), "the site was edited");
    assert_eq!(w.marks(Some(7)), 0, "{:?}", w.writes_of(7));
    assert!(world.wrote().is_empty(), "{:?}", world.wrote());
    w.store_refuses(
        "question-known 7",
        78,
        "store: corrupt: the file is not a database",
    );
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 78, "{}", r.out);
    assert!(patched_of(&world, 7).is_empty(), "the site was edited");
    assert!(world.wrote().is_empty(), "{:?}", world.wrote());
    no_pinned_tool_ran(&w);
}
