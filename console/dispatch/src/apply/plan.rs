//! The end of a planning turn: the turn's exit
//! status collected (plan_collect, plan_finish), its question posted
//! (plan_post) unless its plan needs none (plan_clear), a plan written onto
//! its issue (plan_update), a turn cut off (plan_recover) or a session Pi
//! lost (plan_lost), and a session ended (plan_end, plan_close; `refine_end`
//! one of `tehas:refine`). The start of a turn is the next
//! part of #254.
//!
//! The text of a drafted plan is checked by `tehas_core::plan`: `made` is the
//! authority that refuses what says nothing of the issue, and the two calls
//! this file makes (`plan_clear` of the draft, and `draft_refused` of the
//! outcome kept for a poll) are pre-checks of it, not the gate. A poll may
//! still read `state/plan-<n>.json.out` and `<keep>/draft.json` for an
//! `update` outcome; when the draft cannot be read, or does not make the text
//! of the outcome out of the issue (`text_over`), the pre-check has no answer
//! and the `update` is not written.

use super::refine_end::OWN;
use super::settle::{holder, OpenRow};
use super::{text, word, Writer, Wrote};
use crate::decide::refine_gone::REFINE;
use crate::decide::{iso, shape};
use crate::read::host::plan_start_file;
use crate::read::queue_shapes::PLAN;
use crate::text::{link_list, plan_sum};
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::PathBuf;
use tehas_core::credit::{Credit, Credited, GrantLabel};
use tehas_core::file::{write_atomic, Temp};
use tehas_core::home::{Home, State};
use tehas_core::log_line;
use tehas_core::plan::{
    carries_update, checked, holds_whole, is_refusal, made, no_room_under, refusal_document,
    says_refusal, text_of, text_over, Refused, APPLY_READY, REFUSED, WHY_MAX,
};
use tehas_core::question::{self, Kind, MAX_OPTIONS};
use tehas_core::verb::{Plans, Verb};

/// The number of the ticket a whole address names: the item the site read
/// out of the address, when it is a ticket of a number. What the site's
/// reading names of no ticket, or of a ticket of no number, is nothing a
/// plan's end keeps, as an address no shape fitted was before.
fn ticket_number(item: &tehas_ports::Item) -> Option<u64> {
    match item {
        tehas_ports::Item::Ticket(tehas_ports::TicketKey::Number(n)) => Some(n.get()),
        _ => None,
    }
}

/// The polls a planning turn may wait on a reading of the site before its
/// end takes it: ten. A site that answers nothing of the filed addresses
/// for that many polls is not coming back this session, and the turn ends
/// with its files kept rather than waiting for ever.
const WAIT_POLLS: u64 = 10;

/// The line the bound of that wait puts on the posted question: what the
/// person reads is that the reading failed, not a silence.
const UNREAD_LINE: &str = "The addresses of what was filed could not be read.";

/// The document of a turn as the runner's answer left it, kept whole for
/// the ask to post: named here so the asks of this file say what they
/// carry.
type Doc = serde_json::Value;

/// plan_sid_ok: a session id the store keeps.
fn sid_ok(s: &str) -> bool {
    (1..=128).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// The depth of a read of an issue whose own text is what a decision reads:
/// the text whole, as a cut one would give a write the wrong base (the
/// cycle reads its park note the same way, `cycle/apply.rs`).
fn whole_read() -> tehas_ports::Depth {
    tehas_ports::Depth::Last {
        notes: std::num::NonZeroU32::new(1).expect("1 is no zero"),
    }
}

/// A text of the outcome, a string or nothing, as `.k // ""` reads it.
fn s<'a>(v: &'a Value, path: &str) -> &'a str {
    v.pointer(path).and_then(Value::as_str).unwrap_or("")
}

/// q_render for a planning turn: the body of its question comment.
pub fn q_render(issue: u64, turn: u64, out: &Value, line: &str) -> String {
    question::q_render(Kind::Plan, issue, turn, out, line)
}

/// The outcome of a poll that refused the drafted plan: `why` is the line the
/// person reads, said once, in the comment the poll posted before it asks
/// anything; the question of the turn holds none of it again, so
/// [`tehas_core::plan::refusal_document`] is asked for nothing there. There is
/// no `update` for a later poll to write, and no box for a person to tick: the
/// tick of Update this issue is the write the refusal stopped, so the answer
/// that moves the session on is a reply.
fn refused_document(why: &str, session: Option<&Value>) -> Value {
    refusal_document(why, "", session)
}

/// Text a planner wrote, masked whole and then disarmed (text::disarm): what
/// goes onto the site of it. A cut comes after, never before.
fn written(text: &str) -> String {
    tehas_core::text::disarm(&tehas_core::mask::text(text, usize::MAX)).into_owned()
}

/// GitHub refuses an issue title longer than this.
const TITLE_MAX: usize = 256;

/// The title and body a drafted plan puts on its issue, as GitHub is given
/// them: masked, as every other planner-authored text is, and the title cut to
/// what GitHub holds. The mask leaves masked text as it is, so the sum of a
/// start taken of this text matches the text the write puts on the issue.
pub(crate) fn update_text(title: &str, body: &str) -> (String, String) {
    (title_made(title, |t| t).0, written(body))
}

/// A title as [`written`] gives it, and whether GitHub's length cuts it.
fn title_made(title: &str, end: fn(&str) -> &str) -> (String, bool) {
    tehas_core::mask::text_made(title, TITLE_MAX, &|t| {
        end(&tehas_core::text::disarm(t)).to_string()
    })
}

/// Whether an issue holds all of a plan's `title`. A space at its end is no
/// part of it.
fn title_fits(title: &str) -> bool {
    !title_made(title, str::trim_end).1
}

/// How the write of a plan onto its issue ended.
enum Planned {
    There,
    Not,
    /// An earlier edit of the issue may still land.
    Held(tehas_core::journal::Hold),
    /// Somebody changed the text the plan was made from.
    Changed,
    /// The same, and an earlier write of the plan got no answer: it may have
    /// been there before the change.
    Maybe,
    /// No sum of that text was kept.
    Unknown,
    /// It was written, and the issue did not read back as it was written.
    NoPlan(Back),
}

/// Why a plan that was written is no plan: how the issue read back.
#[derive(Clone, Copy)]
enum Back {
    /// The issue could not be read after the write.
    Unread,
    /// It holds what was written, but its request block or its contract does
    /// not hold.
    Broken,
    /// It holds less than was written.
    Cut,
    /// It holds something else: somebody edited it after the write.
    Changed,
    /// It still holds the text from before the write: the write is not seen.
    Unseen,
}

/// The word of `.readback` that a read-back matched: the plan is written.
const HOLDS: &str = "holds";

impl Back {
    /// The word kept in `.readback`, so a later poll knows the plan is none.
    fn word(self) -> &'static str {
        match self {
            Back::Unread => "unread",
            Back::Broken => "broken",
            Back::Cut => "cut",
            Back::Changed => "changed",
            Back::Unseen => "unseen",
        }
    }

    fn of_word(word: &str) -> Back {
        match word.trim() {
            "broken" => Back::Broken,
            "cut" => Back::Cut,
            "changed" => Back::Changed,
            "unseen" => Back::Unseen,
            _ => Back::Unread,
        }
    }

    /// The log's reason, then what the person is told.
    fn words(self) -> (&'static str, &'static str) {
        match self {
            Back::Unread => (
                "the issue could not be read back after the write",
                "Tehas wrote its plan onto this issue, but could not read the issue back to check it. So the plan is not taken: nothing starts from it, and Tehas writes nothing more onto the issue.",
            ),
            Back::Broken => (
                "the issue read back without a request block that matches its hash, or with a contract that does not name it",
                "Tehas wrote its plan onto this issue, but on reading it back the request block does not match its hash, or the contract does not name it. So the plan is not taken: nothing starts from it, and Tehas writes nothing more onto the issue.",
            ),
            Back::Cut => (
                "the issue read back with less than was written",
                "Tehas wrote its plan onto this issue, but the issue holds only part of it: the write was cut. So the plan is not taken: nothing starts from it, and Tehas does not write it again.",
            ),
            Back::Changed => (
                "the issue was edited between the write and its read-back",
                "Tehas wrote its plan onto this issue, and the text was changed before Tehas read it back. That edit is left as it is: Tehas writes nothing over it, and nothing starts from the plan.",
            ),
            Back::Unseen => (
                "the issue read back with the text from before the write",
                "Tehas wrote its plan onto this issue, but reading the issue back still gives the text from before the write, so the write is not seen. So the plan is not taken: nothing starts from it, and Tehas does not write it again.",
            ),
        }
    }
}

/// What ends a session whose plan is written: the words, and the text the
/// plan replaced, quoted, for when the plan is none.
pub(crate) struct Said<'a> {
    pub text: &'a str,
    pub replaced: &'a str,
}

impl<'a> Said<'a> {
    /// Words with no quote of a replaced text.
    #[cfg(test)]
    pub(crate) fn of(text: &'a str) -> Said<'a> {
        Said { text, replaced: "" }
    }
}

/// What the issue is told whose text was changed after its plan's session read
/// it, before the turn or during it.
const NOT_OVER: &str = "Tehas did not write its plan onto this issue. The title or the text was changed after the planning session had read it, and a plan never goes over a person's edit.";

/// What the issue is told whose text is neither the one read nor the plan while
/// nobody knows whether the plan was on it. It can be a person's, or the plan as
/// an earlier write left it.
const NOT_SURE: &str = "It is not known whether Tehas wrote its plan onto this issue: the write got no answer, and the title or the text is now neither what the planning session read nor the plan as Tehas would write it now. A person may have changed it, or it may be the plan as an earlier write left it. Look at what the issue says: Tehas writes nothing over it.";

/// What the issue is told whose plan was made from a text nobody kept a sum
/// of: a session of a release before this one, or a poll that died between
/// the session's record and the sum.
const NOT_KNOWN: &str = "Tehas did not write its plan onto this issue. There is no record of the text the plan was made from: the factory was updated or stopped as the planning session began. So Tehas cannot tell whether somebody changed the text since.";

/// Why a plan with no open points asks when a part of it would be lost.
const CUT: &str = "the issue cannot hold the whole plan, so it would be cut";

/// The mark of an outcome whose question had **Update this issue** taken
/// out, as the issue cannot hold its plan whole.
const CUT_MARK: &str = "cut";

/// The mark of such an outcome when no shorter plan would fit either: the
/// issue's own block fills the room.
const NO_ROOM: &str = "no room";

/// How a drafted plan would go onto its issue as the issue is now.
enum Fits {
    Whole,
    Cut,
    /// Cut, and the issue's own block leaves no room for any plan.
    NoRoom,
}

/// What the person is told after the cut when the issue's own block leaves
/// no room for a plan: a shorter plan would be cut as well.
fn no_room() -> String {
    format!("Here no shorter plan fits either: the `pi-spec v1` block in this issue's text fills all the room the issue has. Make that block shorter, then apply the label `{PLAN}` to plan anew, or end the session.")
}

/// The words of an issue that holds the plan as a release before this one
/// wrote it, cut, when the answer to that write was lost before the update.
/// Said after [`APPLY_READY`], as that release said it.
const CUT_THERE: &str = "The release before this one wrote the plan, and cut it at its end: it was longer than the issue can hold. Nothing more was written and no work starts on it, so read it first.";

/// What the question of such a plan says in place of the tick it does not
/// offer: a cut could land in the contract or in the request it was made from.
const CUT_ASKED: &str = "This issue cannot hold the whole plan, so **Update this issue** is not offered: Tehas never writes a cut plan, as the cut could take the contract or the request. Reply to make the plan or its title shorter, and the next turn drafts it again.";

/// What the issue is told whose plan was ticked, or kept to start, when the
/// issue could not hold it whole: nothing is written.
fn cut_refused() -> String {
    format!("{REFUSED}: {CUT}. The plan stands as shown and nothing was written. Reply to make the plan or its title shorter, and the next turn drafts it again.")
}

/// How the text gets its plan after either.
fn plan_anew(why: &str) -> String {
    let label = crate::read::queue_shapes::PLAN;
    format!("{why} The title and the text are as they were left. To get a plan of them, apply the label `{label}` to this issue: a new planning session then starts from the text as it is.")
}

/// `why`, then how to plan anew an issue that may hold a written plan, or a
/// part of it, instead of the person's text: put `what` back first.
fn plan_back(why: &str, what: &str) -> String {
    let label = crate::read::queue_shapes::PLAN;
    format!("{why} The issue may now hold the plan, or a part of it, instead of your text, and a new planning session would plan from that. To get a plan of your text, put back {what} first, then apply the label `{label}` to this issue.")
}

/// The sum of an issue's title and text, whatever its line ends.
fn text_sum(title: &str, text: &str) -> String {
    let text = text.replace('\r', "");
    tehas_core::sum::sha256_hex(format!("{}\n{}", title.trim(), text.trim_end()).as_bytes())
}

/// The shape of `store plan-view`, whole: the session as plan_view gives it, which the
/// analytics program reads. decide's shape is its answers and notes; this
/// adds the session, its turns and options, its states and its times.
pub fn plan_view(row: &Value) -> Value {
    let mut v = shape(row);
    if v.is_null() {
        return v;
    }
    let k = |x: &str| row.get(x).cloned().unwrap_or(Value::Null);
    v["session"] = match row.get("session") {
        None | Some(Value::Null) | Some(Value::Bool(false)) => json!(""),
        Some(x) => x.clone(),
    };
    for x in ["turns", "pending", "failed", "running"] {
        v[x] = k(x);
    }
    v["options"] = match row.get("options") {
        None | Some(Value::Null) | Some(Value::Bool(false)) => json!([]),
        Some(x) => x.clone(),
    };
    if let Some(at) = row.get("started_at").and_then(Value::as_u64) {
        v["startedAt"] = json!(iso(at));
    }
    if let Some(c) = row.get("comment_id").filter(|c| !c.is_null()) {
        v["comment"] = c.clone();
    }
    if row.get("lost") == Some(&json!(true)) {
        v["lost"] = json!(true);
    }
    if let Some(f) = row
        .get("filed")
        .filter(|f| f.as_array().is_some_and(|a| !a.is_empty()))
    {
        v["filed"] = f.clone();
    }
    v
}

/// Why a poll will not write the `update` of its outcome. Both refusals leave
/// the session open for a reply; they differ in what the person is told. The
/// outcome this reads is always a document that carries an `update` of two
/// strings: `plan_post` asks nothing of one that does not, as it holds no text
/// for the write and the pre-check has nothing to refuse.
enum DraftCheck {
    /// The draft behind the document holds text the check lets through,
    /// whether the document holds all of it, and whether the issue's own block
    /// leaves room for any plan under it.
    Write { whole: bool, room: bool },
    /// The draft is cut on this issue, but no write would go over it: the
    /// issue holds the plan already, as a release before this one wrote it
    /// cut, or somebody changed its text. What `plan_write` would have found.
    Gone(Planned),
    /// The rule the draft's own text failed, in a [`Refused`] whose line the
    /// poll posts as its own comment. The document keeps the `update` it
    /// holds on disk, as `plan_clear` leaves the outcome for a clear draft it
    /// refused, so the plan is there to tick again after the reply.
    Refused(Refused),
    /// No answer: the kept draft is gone, is no document, or makes another
    /// text of the issue than this outcome would write. The document came from
    /// a writer this poll cannot see the text of, so the `update` goes and the
    /// question of the turn asks; the reason is for the log, not the issue.
    Unknown(String),
    /// The issue the plan goes onto could not be read: the next poll asks.
    Unread,
}

/// The words of the ask that travel together through a posted turn: the
/// poll's count, the comment already posted for the turn, and whether its
/// posting failed.
struct AskWords {
    turns: u64,
    comment: String,
    failed: bool,
}

impl Writer {
    /// The site's reading of a list of whole addresses, in their order:
    /// one reading of the site for the whole list (the wiring's
    /// `named_link`), answering `NoItem` for an address it names no item
    /// and `Unread` for one whose reading may have failed and is not
    /// judged.
    fn named(&self, urls: &[String]) -> Vec<crate::apply::LinkRead> {
        (self.named_link)(urls)
    }

    /// Whether any reading of the list may have failed: a caller that
    /// would judge or remove what it filed stops and lets the next ask
    /// read again.
    fn any_unread(reads: &[crate::apply::LinkRead]) -> bool {
        reads
            .iter()
            .any(|r| matches!(r, crate::apply::LinkRead::Unread))
    }

    /// A filed address as the end keeps it and the posted line names it
    /// when no reading named it: trimmed, its closing slash gone (a
    /// closing slash is no word of the address), and no line ends or
    /// nulls, as every string this file lets a person read.
    fn clean_addr(u: &str) -> String {
        u.trim()
            .trim_end_matches('/')
            .replace(['\r', '\n'], " ")
            .replace('\0', "")
    }

    /// The line the bound of the reading wait puts on the posted question,
    /// naming each address the turn filed, cleaned: the addresses live on
    /// the record of that end alone, and the question the person reads
    /// says what it holds.
    fn unread_line(addrs: &[String]) -> String {
        let said: Vec<String> = addrs.iter().map(|u| Self::clean_addr(u)).collect();
        if said.is_empty() {
            return UNREAD_LINE.to_string();
        }
        format!("{UNREAD_LINE} {}", said.join(", "))
    }

    /// One poll of the wait on a reading of the site, counted as one
    /// count: the bump answered, with whether the bound of the wait
    /// stands. None when the count could not be kept: never an end no
    /// count proved, and never a wait that is not counted either.
    fn wait_poll(&mut self, n: u64) -> Option<bool> {
        self.calls
            .store(&Verb::PlanWait { issue: n })
            .ok()
            .and_then(|v| v.pointer("/waits").and_then(Value::as_u64))
            .map(|waits| waits >= WAIT_POLLS)
    }

    pub(super) fn st(&self, n: u64, end: &str) -> PathBuf {
        Home::new(&self.home).plan_file(n, end)
    }

    pub(super) fn keep(&self, n: u64) -> PathBuf {
        PathBuf::from(format!("{}-plan-{n}.keep", self.host.work_dir))
    }

    /// The outcome the turn left, or nothing. Read as a regular file under the
    /// shared bound: a link, a directory, a file that grew past the bound or
    /// one that cannot be opened is no outcome, the same answer as no file at
    /// all, so the poll takes the turn's text from nothing rather than from a
    /// file it cannot vouch for.
    fn outcome(&self, n: u64) -> Value {
        tehas_core::file::read_regular(&self.st(n, ".out"), tehas_core::file::READ_BOUND)
            .ok()
            .and_then(|(bytes, _)| serde_json::from_slice(&bytes).ok())
            .unwrap_or(Value::Null)
    }

    /// plan_show: the session on record, or the warning that it could not be
    /// read. The outcome file is read beside it: the two belong to one turn,
    /// and a caller that took the trouble to read the session has seen the
    /// document the turn left with it, so a later read of the file cannot pick
    /// up what a refusal rewrote.
    fn plan_show(&mut self, n: u64, log: &mut Vec<String>) -> Option<(Value, Value)> {
        match self.calls.store(&Verb::PlanShow(Plans::Issue(n))) {
            Ok(v) => {
                let out = self.outcome(n);
                Some((v, out))
            }
            Err(f) => {
                log.push(format!(
                    "WARN: the planning record of #{n} could not be read ({}); the next poll tries again",
                    word(&f)
                ));
                None
            }
        }
    }

    /// plan_files_rm: the files beside a session that ended.
    fn plan_files_rm(&self, n: u64) {
        let _ = std::fs::remove_file(self.st(n, ".out"));
        // The sibling a turn killed mid-keep left behind: no reader of it
        // exists, so the session that ended takes it out.
        let _ = std::fs::remove_file(self.st(n, ".out.new"));
        let _ = std::fs::remove_file(self.st(n, ".rc"));
        let _ = std::fs::remove_file(self.st(n, ".image"));
        let _ = std::fs::remove_file(self.st(n, ".over"));
        let _ = std::fs::remove_file(self.st(n, ".readback"));
        let _ = std::fs::remove_file(self.st(n, ".refused"));
        let _ = std::fs::remove_dir_all(self.keep(n));
        self.plan_brief_rm(n);
    }

    fn plan_brief_rm(&self, n: u64) {
        let prefix = format!("plan-{n}.brief.");
        for e in std::fs::read_dir(self.home.join("tmp"))
            .into_iter()
            .flatten()
            .flatten()
        {
            if e.file_name().to_string_lossy().starts_with(&prefix) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }

    /// A label change on an issue, journaled; false when it did not land.
    /// One write of the tickets port a part: every mark that goes on first,
    /// then each that comes off, so a stop between leaves the issue more
    /// held, never unflagged. A part that failed, or may have been
    /// posted, leaves its line in the poll's log.
    pub(crate) fn edit_labels(
        &mut self,
        n: u64,
        flags: &[(&str, &str)],
        log: &mut Vec<String>,
    ) -> bool {
        let fail = format!("WARN: a label change of #{n} failed");
        let Some(key) = super::ticket(n) else {
            return false;
        };
        let on = flags.iter().filter(|(f, _)| *f == "--add-label");
        let off = flags.iter().filter(|(f, _)| *f != "--add-label");
        on.map(|(_, l)| (*l, true))
            .chain(off.map(|(_, l)| (*l, false)))
            .all(|(label, on)| self.mark_part(n, &key, label, on, &fail, log))
    }

    /// Whether the label change `flags` of issue `n` waits for no open row, as
    /// the journal is now. False, and said, where a part would be held, or
    /// where the open rows could not be read.
    pub(super) fn labels_free(
        &mut self,
        n: u64,
        flags: &[(&str, &str)],
        log: &mut Vec<String>,
    ) -> bool {
        // The settle said it.
        if self.open_unread {
            return false;
        }
        let Some(open) = self.journal_open(log) else {
            return false;
        };
        let Some(key) = super::ticket(n) else {
            return true;
        };
        let open: Vec<OpenRow> = open
            .iter()
            .filter_map(|a| OpenRow::deserialize(a).ok())
            .collect();
        let hold = flags
            .iter()
            .filter_map(|(f, l)| self.label_write(&key, l, *f == "--add-label"))
            // One the settle found done is not sent.
            .filter(|w| !self.write_looked(n, w))
            .filter_map(|w| holder(&open, &self.repo, &w))
            .max_by_key(|h| h.ended);
        if let Some(hold) = &hold {
            self.held(n, "the label change of a planning turn", hold, log);
        }
        hold.is_none()
    }

    /// Keeps the sum of the text a plan is made from, the one its brief holds:
    /// the plan is written over that text and no other. False when it could
    /// not be kept.
    pub(super) fn plan_over_keep(&self, n: u64, title: &str, body: &str) -> bool {
        std::fs::write(self.st(n, ".over"), text_sum(title, body)).is_ok()
    }

    fn plan_ticket(&mut self, n: u64) -> Option<tehas_ports::Ticket> {
        let one = std::num::NonZeroU32::new(1).expect("1 is no zero");
        let (key, h) = (super::ticket(n)?, self.ports.as_mut()?);
        let depth = tehas_ports::Depth::Last { notes: one };
        h.tickets.ticket(&key, depth, None).ok()
    }

    /// Whether a write of the plan whose sum is `plan` would go over `now`:
    /// what the record of its text says then, or how the write ends unsent.
    fn plan_goes(&self, n: u64, now: &tehas_ports::Ticket, plan: &str) -> Result<String, Planned> {
        if text_sum(&now.digest.title, &now.text) == plan {
            return Err(Planned::There);
        }
        // The brief holds the text as the site has it, our markers in it.
        let raw = now.raw.as_deref().unwrap_or(&now.text);
        let kept = match std::fs::read_to_string(self.st(n, ".over")) {
            Ok(kept) => kept,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(Planned::Unknown),
            Err(_) => return Err(Planned::Not),
        };
        // A second line says that a write of the plan was begun, and no answer
        // took the line off again.
        let over = kept.lines().next().unwrap_or_default();
        if over == plan {
            return Err(Planned::There);
        }
        if over != text_sum(&now.digest.title, raw) {
            return Err(match kept.lines().count() {
                2 => Planned::Maybe,
                _ => Planned::Changed,
            });
        }
        Ok(kept)
    }

    /// The plan made the issue's text, over the text it was made from alone:
    /// one a person changed since is never written over
    /// (tehas-app/tehas-factory#5844).
    ///
    /// The note that the plan is written, `.readback` = [`HOLDS`] with
    /// `.over` = the plan's sum, is kept only behind a read-back of the issue
    /// that matched. A poll that stops anywhere between the write and that
    /// note leaves `.over` saying that a write was begun; the next poll then
    /// reads the issue back before anything else, and an issue that holds the
    /// plan by its sum alone is read back the same way, request block and
    /// all. With no write begun and no note, no write was sent.
    fn plan_write(&mut self, n: u64, title: String, body: &str) -> Planned {
        // A plan that read back otherwise once is none, and is never written
        // again by a later poll of the same session.
        match std::fs::read_to_string(self.st(n, ".readback")) {
            Ok(word) if word.trim() == HOLDS => return Planned::There,
            Ok(word) => return Planned::NoPlan(Back::of_word(&word)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Planned::Not,
        }
        let Some(now) = self.plan_ticket(n) else {
            return Planned::Not;
        };
        let plan = text_sum(&title, body);
        let written = (title.clone(), body.to_string());
        let kept = std::fs::read_to_string(self.st(n, ".over")).unwrap_or_default();
        let over = kept.lines().next().unwrap_or_default();
        let begun = kept.lines().count() == 2;
        let raw = now.raw.as_deref().unwrap_or(&now.text);
        // A begun write the issue does not hold yet, the text it was made
        // from being there still, is written again below.
        let unsent = begun
            && over == text_sum(&now.digest.title, raw)
            && text_sum(&now.digest.title, &now.text) != plan;
        if !unsent && (begun || over == plan || text_sum(&now.digest.title, &now.text) == plan) {
            let read = (now.digest.title.as_str(), now.text.as_str());
            match tehas_core::plan::read_back((&written.0, &written.1), read) {
                tehas_core::plan::ReadBack::Holds => return self.plan_holds(n, &plan),
                tehas_core::plan::ReadBack::Broken => return self.plan_none(n, Back::Broken),
                tehas_core::plan::ReadBack::Cut if begun => return self.plan_none(n, Back::Cut),
                // A begun write and a text that is neither: what the record
                // of the text says below.
                tehas_core::plan::ReadBack::Changed if begun => {}
                // No write was sent in this session, as one that matched
                // leaves its word first: the plan is the text it was made
                // from, and a person changed that text since.
                tehas_core::plan::ReadBack::Cut | tehas_core::plan::ReadBack::Changed => {
                    return Planned::Changed
                }
            }
        }
        let kept = match self.plan_goes(n, &now, &plan) {
            Ok(kept) => kept,
            // Each way the issue holds the plan was read back above; what is
            // left is a begun write of a plan that is its own text, under an
            // edit: whether it landed before the edit nobody knows.
            Err(Planned::There) => return Planned::Maybe,
            Err(unsent) => return unsent,
        };
        let over = kept.lines().next().unwrap_or_default();
        if std::fs::write(self.st(n, ".over"), format!("{over}\nsent")).is_err() {
            return Planned::Not;
        }
        let edit = tehas_ports::Write::EditTicket {
            ticket: now.digest.key.clone(),
            title: Some(title),
            text: Some(tehas_ports::Body::Text(body.to_string())),
            markers: tehas_ports::MarkerEdit::default(),
            since: now.digest.revision.clone(),
        };
        match self.send(n, &edit) {
            Wrote::Done(_) => self.plan_read_back(n, &written, over, &plan),
            Wrote::Unknown(..) => Planned::Not,
            unsent => {
                let _ = std::fs::write(self.st(n, ".over"), &kept);
                match unsent {
                    Wrote::Held(hold) => Planned::Held(hold),
                    _ => Planned::Not,
                }
            }
        }
    }

    /// The issue read again after its plan's write: the plan is taken only
    /// when it reads back as written, its request block and contract whole.
    /// Any other read is no plan, kept so, and never written again. `over`
    /// is the sum of the text the plan was written over: a read that still
    /// gives it has not seen the write.
    fn plan_read_back(
        &mut self,
        n: u64,
        written: &(String, String),
        over: &str,
        plan: &str,
    ) -> Planned {
        let Some(now) = self.plan_ticket(n) else {
            return self.plan_none(n, Back::Unread);
        };
        let read = (now.digest.title.as_str(), now.text.as_str());
        let raw = now.raw.as_deref().unwrap_or(&now.text);
        match tehas_core::plan::read_back((&written.0, &written.1), read) {
            tehas_core::plan::ReadBack::Holds => self.plan_holds(n, plan),
            tehas_core::plan::ReadBack::Broken => self.plan_none(n, Back::Broken),
            tehas_core::plan::ReadBack::Cut => self.plan_none(n, Back::Cut),
            tehas_core::plan::ReadBack::Changed if over == text_sum(&now.digest.title, raw) => {
                self.plan_none(n, Back::Unseen)
            }
            tehas_core::plan::ReadBack::Changed => self.plan_none(n, Back::Changed),
        }
    }

    /// The note that the plan is written, behind a read-back that matched:
    /// the word, then the plan's sum. The word first, so a sum of the plan
    /// with no word beside it and no write begun says that no write was
    /// sent: the plan is the text it was made from. A poll that stops before
    /// the word reads back again.
    fn plan_holds(&self, n: u64, plan: &str) -> Planned {
        if std::fs::write(self.st(n, ".readback"), HOLDS).is_err()
            || std::fs::write(self.st(n, ".over"), plan).is_err()
        {
            return Planned::Not;
        }
        Planned::There
    }

    /// A plan that is none, kept so for the polls after this one. Where the
    /// word cannot be kept, the next poll reads the issue back again and
    /// finds the same.
    fn plan_none(&self, n: u64, back: Back) -> Planned {
        let _ = std::fs::write(self.st(n, ".readback"), back.word());
        Planned::NoPlan(back)
    }

    /// The plan_collect action: a turn that left its exit status is
    /// finished; one that did not was cut off.
    pub(super) fn plan_collect_action(&mut self, n: u64, log: &mut Vec<String>) {
        if self.st(n, ".rc").is_file() {
            self.plan_collect(n, log);
        } else {
            // Under the turn's lock: one begun by hand since the poll looked
            // has its container under the same name.
            let lock = self.st(n, ".lock");
            let Ok(Some(mine)) = tehas_core::lock::try_lock(&lock) else {
                if !self.said_refused(n, log) {
                    log.push(log_line::skip(n, format!("a planning turn holds its lock now, so the container tehas-plan-{n} was kept; the turn that was cut off is finished after it")));
                }
                return;
            };
            if let Some(args) = self.refused_turn(n) {
                self.plan_again(n, args, mine, log);
                return;
            }
            let name = tehas_core::sandbox::turn_container(n);
            let why = format!("the planning turn of #{n} was cut off");
            self.reap_ours(n, &name, &why, log);
            drop(mine);
            self.plan_recover(n, log);
        }
    }

    /// Whether the unit of a turn was refused its lock, which is said.
    pub(super) fn said_refused(&self, n: u64, log: &mut Vec<String>) -> bool {
        let refused = self.st(n, ".refused").exists();
        if refused {
            let since = tehas_core::lock::since(&self.st(n, ".lock")).unwrap_or_default();
            log.push(crate::decide::waits_behind(n, &since));
        }
        refused
    }

    /// What a turn whose unit was refused the lock was given, from the
    /// command it left: the program and the places in that command are of the
    /// release that wrote it, so they are not taken from it. That turn never
    /// began.
    fn refused_turn(&self, n: u64) -> Option<Vec<String>> {
        let text = std::fs::read_to_string(self.st(n, ".refused")).ok()?;
        let cmd: Vec<&str> = text.split_terminator('\0').collect();
        let mut args = Vec::new();
        for flag in ["--brief", "--session", "--answer", "--comment"] {
            let at = cmd.iter().position(|w| *w == flag);
            if let Some(value) = at.and_then(|i| cmd.get(i + 1)) {
                args.extend([flag.to_string(), value.to_string()]);
            }
        }
        (!args.is_empty()).then_some(args)
    }

    /// The turn that was refused the lock, started now that it is free: the
    /// same turn, so nothing is counted, no label moves and nothing is said.
    /// It ends the poll, as every start of a turn does. A turn nobody wants
    /// any more ends its session instead, and one that cannot be read or
    /// started now waits for the next poll and holds up nothing else.
    fn plan_again(
        &mut self,
        n: u64,
        args: Vec<String>,
        mine: tehas_core::lock::Held,
        log: &mut Vec<String>,
    ) {
        let left = self.st(n, ".refused");
        let Some((show, _)) = self.plan_show(n, log) else {
            return;
        };
        if show.pointer("/planning/running") != Some(&json!(true)) {
            let _ = std::fs::remove_file(&left);
            log.push(format!(
                "planning #{n}: its session is over, so the turn that waited does not run"
            ));
            return;
        }
        if s(&show, "/planning/label") == REFINE {
            drop(mine);
            self.plan_post(n, log);
            return;
        }
        let Some(now) = self.issue_digest(n) else {
            log.push(format!(
                "WARN: #{n} could not be read, so its planning turn still waits; the next poll tries again"
            ));
            return;
        };
        let word = crate::read::queue_shapes::PLANNING;
        // A read-only host puts no mark on, so its absence says nothing there.
        let off =
            !self.host.read_only && (self.mark_of)(word).is_some_and(|m| !now.marks.contains(&m));
        let why = match now.state {
            tehas_ports::TicketState::Closed(_) => Some("its issue was closed".to_string()),
            tehas_ports::TicketState::Open if off => Some(format!("{word} was taken off by hand")),
            tehas_ports::TicketState::Open => None,
        };
        if let Some(why) = why {
            if self.plan_close(n, log) {
                self.plans_ended.push(n);
                log.push(format!(
                    "planning #{n} ended: {why} while its turn waited, so the turn does not run"
                ));
            }
            return;
        }
        self.note_image(n);
        let kept = std::fs::read(&left);
        let _ = std::fs::remove_file(&left);
        let cmd = self.turn_cmd(n, args);
        let started = self.plan_launch(n, &cmd, mine);
        if started && self.said_refused(n, log) {
            return;
        }
        if started {
            self.status_due = true;
            self.ended = Some(0);
            log.push(format!(
                "planning #{n}: its own turn waited and runs now as tehas-plan-{n}.service"
            ));
            return;
        }
        if let Ok(kept) = kept {
            let _ = std::fs::write(&left, kept);
        }
        log.push(format!(
            "ERROR: could not start the planning turn of #{n} that waits; the next poll tries again"
        ));
    }

    pub(super) fn plan_collect(&mut self, n: u64, log: &mut Vec<String>) {
        let rc = std::fs::read_to_string(self.st(n, ".rc")).unwrap_or_default();
        let rc = rc.trim_end_matches('\n');
        let rc = if !rc.is_empty() && rc.bytes().all(|b| b.is_ascii_digit()) {
            rc.to_string()
        } else {
            "not readable".to_string()
        };
        let Some(show) = self.plan_show(n, log).map(|(show, _)| show) else {
            return;
        };
        if rc == tehas_core::exit::plan::WITHDRAWN.to_string() {
            match s(&show, "/planning/label") {
                REFINE => drop(self.plan_post(n, log)),
                _ => self.plan_withdrawn(n, log),
            }
            return;
        }
        let turns = show
            .pointer("/planning/turns")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let sid = s(&show, "/planning/session").to_string();
        self.plan_finish(n, &rc, turns, &sid, log);
    }

    /// The end of a turn that a person took back while it waited for its
    /// token: its session is over and its mark comes off. Nothing failed, so
    /// nobody is asked for and nothing is said on the issue. What cannot be
    /// written now is tried again by the next poll, which finds the status.
    fn plan_withdrawn(&mut self, n: u64, log: &mut Vec<String>) {
        let word = crate::read::queue_shapes::PLANNING;
        if !self.edit_labels(n, &[("--remove-label", word)], log) {
            log.push(format!(
                "WARN: could not take {word} off #{n}, so its session is not ended yet"
            ));
            return;
        }
        if self.plan_close(n, log) {
            self.plans_ended.push(n);
            log.push(format!(
                "planning #{n} ended: it was taken back while its turn waited for a token, so the turn does not run"
            ));
        }
    }

    fn plan_recover(&mut self, n: u64, log: &mut Vec<String>) {
        // What a cut-off turn left is no outcome. The ending of a session is, and
        // so is one that says that its issue could not be read.
        if !self.refine_ending(n) && !self.unread_said(n) {
            let _ = std::fs::remove_file(self.st(n, ".out"));
        }
        let Some(show) = self.plan_show(n, log).map(|(show, _)| show) else {
            return;
        };
        if show.pointer("/planning/lost") == Some(&json!(true)) {
            self.plan_lost(n, s(&show, "/planning/label"), log);
            return;
        }
        log.push(format!("planning #{n}: a turn was cut off"));
        let turns = show
            .pointer("/planning/turns")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let sid = s(&show, "/planning/session").to_string();
        self.plan_finish(n, "interrupted", turns, &sid, log);
    }

    fn plan_lost(&mut self, n: u64, label: &str, log: &mut Vec<String>) -> bool {
        if label == REFINE {
            return self.plan_post(n, log);
        }
        let host = self.host.name.clone();
        self.plan_end(n, &format!("Tehas ended this planning session: pi-rukas has no record of it on `{host}` any more, so the last answer was not given to the planner. Apply `tehas:plan` again to start a new session."), true, false, log)
    }

    /// plan_ended: the turn's end on record, then its exit status off. The
    /// store's answer, or None with the status kept for the next poll.
    fn plan_ended(&mut self, n: u64, end: &Verb, log: &mut Vec<String>) -> Option<Value> {
        match self.calls.store(end) {
            Ok(v) => {
                let _ = std::fs::remove_file(self.st(n, ".rc"));
                Some(v)
            }
            Err(f) => {
                log.push(format!(
                    "WARN: the end of the planning turn of #{n} could not be recorded ({}); the next poll tries again",
                    word(&f)
                ));
                None
            }
        }
    }

    /// The turn's end for the factory's analytics, with the session as
    /// plan_view gives it and the image's pi-rukas.
    fn analytics_plan(&mut self, n: u64, show: &Value, rc: &str, log: &mut Vec<String>) {
        if self.host.analytics.is_none() {
            return;
        }
        let facts = show.get("planning").map(plan_view).unwrap_or(Value::Null);
        let at_start = std::fs::read_to_string(self.st(n, ".image")).ok();
        let _ = std::fs::remove_file(self.st(n, ".image"));
        let image = turn_image(at_start.as_deref(), &self.image_line());
        // A new file only the tehas user reads, as mktemp makes it.
        use std::io::Write as _;
        use std::os::unix::fs::OpenOptionsExt;
        let made = self.scratch("analytics-facts").and_then(|path| {
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&path)
                .ok()?;
            if f.write_all(format!("{facts}\n").as_bytes()).is_ok() {
                Some(path)
            } else {
                let _ = std::fs::remove_file(&path);
                None
            }
        });
        let Some(path) = made else {
            log.push("WARN analytics plan: no facts written".into());
            return;
        };
        let mut args: Vec<String> = vec![
            "plan".into(),
            n.to_string(),
            "--facts".into(),
            path.to_string_lossy().into_owned(),
            "--rc".into(),
            rc.replace(' ', "-"),
        ];
        for (flag, v) in [
            ("--rukas-image", image.commit),
            ("--image", image.id),
            ("--image-built", image.built),
        ] {
            if !v.is_empty() {
                args.extend([flag.into(), v]);
            }
        }
        self.analytics(&args, log);
        let _ = std::fs::remove_file(&path);
    }

    /// The sandbox image as the turn starts, for its end to record: a
    /// rebuild while the turn runs does not change what it ran.
    pub(super) fn note_image(&self, n: u64) {
        let path = self.st(n, ".image");
        let _ = std::fs::remove_file(&path);
        if self.host.analytics.is_some() {
            let _ = std::fs::write(&path, self.image_line());
        }
    }

    /// What docker says of the sandbox image, one line, or nothing.
    fn image_line(&self) -> String {
        let r = crate::read::run::run(
            &self.docker,
            &[
                "image".into(),
                "inspect".into(),
                "--format".into(),
                "{{index .Config.Labels \"tehas.rukas\"}}|{{index .Config.Labels \"tehas.rukas.images\"}}|{{.Id}}|{{.Created}}"
                    .into(),
                self.host.image.clone(),
            ],
            std::time::Duration::from_secs(30),
        );
        match r.whole() {
            true => r.out.lines().next().unwrap_or("").to_string(),
            false => String::new(),
        }
    }

    pub(super) fn plan_finish(
        &mut self,
        n: u64,
        rc: &str,
        turns0: u64,
        sid: &str,
        log: &mut Vec<String>,
    ) -> bool {
        let turns = turns0 + 1;
        let Some(show) = self.plan_show(n, log).map(|(show, _)| show) else {
            return false;
        };
        let label = s(&show, "/planning/label").to_string();
        if label == REFINE && self.refine_ending(n) {
            return self.plan_post(n, log);
        }
        self.analytics_plan(n, &show, rc, log);
        let (outcome, end_rc): (&str, Option<String>) = match rc {
            "0" => ("finished", Some("0".into())),
            "interrupted" => ("interrupted", None),
            "not started" => ("not-started", None),
            "not readable" => ("not-readable", None),
            _ => ("failed", Some(rc.into())),
        };
        let why = match rc {
            "interrupted" => "was cut off, for example by a restart of the host".to_string(),
            "not started" => "could not be started as a unit".to_string(),
            "not readable" => "left an exit status that cannot be read".to_string(),
            _ => format!("exited with status {rc}"),
        };
        let numeric = !rc.is_empty() && rc.bytes().all(|b| b.is_ascii_digit());
        let out = self.outcome(n);
        let out_path = self.st(n, ".out").to_string_lossy().into_owned();
        if rc != "0" && out.get("lost") == Some(&json!(true)) {
            let ended_call = Verb::PlanEnd {
                issue: n,
                turn: turns.to_string(),
                outcome: "lost".into(),
                rc: numeric.then(|| rc.to_string()),
                session: None,
                options: Vec::new(),
                filed: Vec::new(),
                out: None,
            };
            if self.plan_ended(n, &ended_call, log).is_none() {
                return false;
            }
            log.push(format!("planning #{n}: Pi no longer has session {sid}"));
            return self.plan_lost(n, &label, log);
        }
        let session = if rc == "0" {
            out.get("session")
                .and_then(Value::as_str)
                .filter(|x| sid_ok(x))
                .unwrap_or("")
        } else {
            ""
        };
        if !session.is_empty() {
            if !self.cut_offer(n, log) {
                return false;
            }
            let out = self.outcome(n);
            let mut labels: Vec<String> = Vec::new();
            let options = out
                .pointer("/question/options")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            for o in options.iter().take(MAX_OPTIONS) {
                let label = match o.get("label").filter(|_| o.is_object()) {
                    None | Some(Value::Null) | Some(Value::Bool(false)) => "-".to_string(),
                    Some(Value::String(x)) => x.clone(),
                    Some(v) => v.to_string(),
                };
                labels.push(label.replace(['\r', '\n'], " ").replace('\0', ""));
            }
            // Each marker the store keeps: the ticket's own number, as the
            // site named it from the address, and the whole address the
            // planner's session gave. The store reads no address back.
            // One reading of the site for the whole list it filed.
            let given: Vec<String> = out
                .get("filed")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect();
            let read = self.named(&given);
            // An address whose reading may have failed is no no item: the
            // end waits, and the next poll reads the links again. The
            // wait has an end: after WAIT_POLLS polls the turn ends with
            // its files kept, so a site that will not answer holds no
            // session open for ever.
            if Self::any_unread(&read) {
                log.push(format!(
                    "WARN: the site could not read the addresses the turn of #{n} filed; the next poll tries again"
                ));
                // The count could not be kept: the wait stands, never an
                // end no count proved.
                let Some(bound) = self.wait_poll(n) else {
                    return false;
                };
                if bound {
                    log.push(format!(
                        "planning #{n}: the site read no answer of the filed addresses in {WAIT_POLLS} polls; the turn ends with its files kept"
                    ));
                    // The boxes the person was shown stand on the record
                    // with the end: the tick of a box is read from the
                    // options on record, and an end that kept none leaves
                    // the tick with nothing to answer. The filed addresses
                    // are kept as the session gave them, cleaned and
                    // without a number: the reading that would name them
                    // is the one that failed, and the next turn reads the
                    // list whole from the record, where no reading of a
                    // later poll is needed to say that this one filed. A
                    // text that is no address stands no filed entry, and
                    // the end does not fail for one: the store would
                    // refuse the whole end, and the turn would stand for
                    // ever, so the text is left out and named in the log.
                    let mut filed: Vec<String> = Vec::new();
                    for u in &given {
                        let kept = Self::clean_addr(u);
                        if tehas_ports::WebLink::new(&kept).is_ok() {
                            filed.push(kept);
                        } else {
                            log.push(format!(
                                "planning #{n}: the turn filed {kept}, which is no address; it stands no filed entry"
                            ));
                        }
                    }
                    return self
                        .plan_ended(
                            n,
                            &Verb::PlanEnd {
                                issue: n,
                                turn: turns.to_string(),
                                outcome: "finished".into(),
                                rc: end_rc,
                                session: Some(session.to_string()),
                                options: labels,
                                filed,
                                out: Some(out_path),
                            },
                            log,
                        )
                        .is_some();
                }
                return false;
            }
            let urls: Vec<String> = read
                .into_iter()
                .filter_map(|read| {
                    let named = match read {
                        crate::apply::LinkRead::Named(named) => named,
                        _ => return None,
                    };
                    // The address is stored as the site named it, whole:
                    // a closing slash is no word of the address, so the
                    // name stands on what the row keeps.
                    Some(format!(
                        "{}={}",
                        ticket_number(&named.item)?,
                        named.link.as_str()
                    ))
                })
                .collect();
            if self
                .plan_ended(
                    n,
                    &Verb::PlanEnd {
                        issue: n,
                        turn: turns.to_string(),
                        outcome: outcome.into(),
                        rc: end_rc,
                        session: Some(session.to_string()),
                        options: labels,
                        filed: urls,
                        out: Some(out_path),
                    },
                    log,
                )
                .is_none()
            {
                return false;
            }
            self.plan_brief_rm(n);
            self.plan_post(n, log);
            log.push(format!("done planning #{n} turn={turns} rc={rc}"));
            return true;
        }
        let sid = if sid.is_empty() {
            out.get("session").and_then(Value::as_str).unwrap_or("")
        } else {
            sid
        };
        let sid = if sid_ok(sid) {
            sid.to_string()
        } else {
            String::new()
        };
        let host = self.host.name.clone();
        if !sid.is_empty() {
            if self
                .plan_ended(
                    n,
                    &Verb::PlanEnd {
                        issue: n,
                        turn: turns.to_string(),
                        outcome: outcome.into(),
                        rc: end_rc,
                        session: (rc != "0").then(|| sid.clone()),
                        options: Vec::new(),
                        filed: Vec::new(),
                        out: Some(out_path),
                    },
                    log,
                )
                .is_none()
            {
                return false;
            }
            self.plan_brief_rm(n);
            // The turn's own words, when it left any: the runner's reason is
            // what a person needs to fix, not the exit status. It came out of
            // the container, so it passes the same boundary as every other
            // agent string this file posts.
            // The scrub runs on the whole reason and the cut after it, so a
            // secret that straddles the bound is masked, not left half shown.
            // It runs before the lines are joined too, for one of several lines.
            let reason = question::masked(s(&out, "/why"), WHY_MAX).replace(['\r', '\n'], " ");
            let reason = question::q_clean(&reason, WHY_MAX);
            let said = if reason.is_empty() {
                why
            } else {
                format!("{why}: {reason}")
            };
            let log_is = format!("The log is `~/tehas/logs/dispatch-plan-{n}.log` on `{host}`.");
            let text = format!("This planning turn did not finish: it {said}. {log_is} Reply in a comment to run the turn again with your reply as the next message, or end the session and apply `tehas:plan` to start a new one.");
            let text = match label.as_str() {
                REFINE => format!("Its last turn did not finish: it {said}. {log_is}"),
                _ => text,
            };
            let said = json!({"text": text, "question": null, OWN: true});
            let _ = std::fs::write(self.st(n, ".out"), format!("{said}\n"));
            self.plan_post(n, log);
            log.push(format!("done planning #{n} turn={turns} rc={rc}"));
            return true;
        }
        if label == REFINE {
            let text = format!("Its first turn did not finish: the runner {why}. The log is `~/tehas/logs/dispatch-plan-{n}.log` on `{host}`.");
            return self.outcome_said(n, &json!({"text": text, OWN: true}))
                && self.plan_post(n, log);
        }
        // No session came into being: the issue goes to a person.
        if !self.edit_labels(
            n,
            &[
                ("--remove-label", "tehas:plan"),
                ("--remove-label", "tehas:planning"),
                ("--add-label", "needs-human-attention"),
            ],
            log,
        ) {
            log.push(format!("WARN: could not hand #{n} to a person after a planning turn that left no session; the next poll tries again"));
            return false;
        }
        if self
            .plan_ended(
                n,
                &Verb::PlanEnd {
                    issue: n,
                    turn: turns.to_string(),
                    outcome: outcome.into(),
                    rc: end_rc,
                    session: None,
                    options: Vec::new(),
                    filed: Vec::new(),
                    out: None,
                },
                log,
            )
            .is_none()
        {
            return false;
        }
        self.say(n, &format!("The planning session could not start (the runner {why}). The log is `~/tehas/logs/dispatch-plan-{n}.log` on `{host}`. Apply `tehas:plan` again to retry."), log);
        self.plan_files_rm(n);
        log.push(format!(
            "done planning #{n} turn={turns} rc={rc}, no session"
        ));
        true
    }

    /// The plan_post action, and the post after a turn: the refusal of a
    /// drafted plan if it holds one, then its question, then its labels, then
    /// the record. Each of those is a write of its own that can end the poll
    /// and leave the rest to the next one, so a poll that fails after the
    /// refusal comment and before the question says the refusal again and
    /// posts no question twice.
    /// plan_post: the refusal of a drafted plan if its outcome holds one, then
    /// its question, then its labels, then the record. Each is a write of its
    /// own that can end the poll and leave the rest to the next one, so a poll
    /// that fails after the refusal comment and before the question says the
    /// refusal again and posts no question twice. The outcome is the document
    /// `plan_show` read with the session, so one read of the file serves the
    /// poll and a refusal that rewrites it cannot be read back as the outcome
    /// of the poll that made it.
    ///
    /// Two layers keep a poll from doing a step twice: the journal, and this
    /// file. Of a refused draft the file is the authoritative one. A keep that
    /// does not land ends the turn before any write of it is journaled, on
    /// both routes: the clear route keeps the refusal before it posts the
    /// comment that says it. A keep that lands then loses the poll is no loss
    /// of record: the next poll reads the refusal out of the file and asks its
    /// reply-only question. The file needs no journal row because a document
    /// is written whole and renamed, so a reader sees one or the other, and
    /// what a half-written sibling leaves behind is not read at all.
    ///
    /// The issue's state is read first: a turn that ends on a closed issue is
    /// dropped, since everything this function does is a write to an issue that
    /// no longer takes one.
    pub(super) fn plan_post(&mut self, n: u64, log: &mut Vec<String>) -> bool {
        let Some((show, kept)) = self.plan_show(n, log) else {
            return false;
        };
        // The issue is read before anything of the turn is written. A turn that
        // ends after a person closed its issue would otherwise post its plan,
        // its open points or its boxes onto a closed issue and put
        // `tehas:question` back on it for the tidy to take off again. The
        // session goes the way `plan_close` ends one whose record is gone: the
        // issue holds nothing of the turn, and the files beside it go with it.
        // A read that answers nothing holds the post rather than closing a
        // session on an answer GitHub did not give.
        match self.issue_state(n) {
            Some(tehas_ports::TicketState::Open) => {}
            Some(_) => {
                if !self.plan_close(n, log) {
                    return false;
                }
                log.push(format!(
                    "planning #{n} dropped: the issue is closed, so nothing of its turn was posted"
                ));
                return true;
            }
            None if s(&show, "/planning/label") == REFINE => return self.refine_unread(n, log),
            None => {
                log.push(format!(
                    "WARN: the state of #{n} could not be read before its planning turn was posted; the next poll tries again"
                ));
                return false;
            }
        }
        let p = show.get("planning").cloned().unwrap_or(Value::Null);
        let turns = p.get("turns").and_then(Value::as_u64).unwrap_or(0);
        let comment = match p.get("comment_id") {
            None | Some(Value::Null) | Some(Value::Bool(false)) => String::new(),
            Some(Value::String(x)) => x.clone(),
            Some(v) => v.to_string(),
        };
        let failed = p.get("failed") == Some(&json!(true));
        if text(&p, "label") == REFINE {
            return self.refine_post(n, log);
        }
        // What `plan_clear` and a refusal of a draft may both rewrite. The
        // outcome a poll leaves for a refused draft goes back to this, so the
        // question of the turn is asked of the document the runner's answer
        // made, and the plan a person can tick again stays in the file.
        let mut out = kept.clone();
        // The refusal of the draft's own text, which the check of #1210 gives
        // for the document this poll holds. It is taken once, here: the two
        // guards below answer for the same draft, and the line a person reads
        // is said once, whichever of them refused it.
        let mut why = if comment.is_empty() && carries_update(&out) {
            match self.draft_refused(n, &out) {
                DraftCheck::Write { whole: true, .. } => None,
                // A plan the issue cannot hold whole is not written, ticked
                // or kept to start: the cut could take its contract.
                DraftCheck::Write { whole: false, room } => {
                    if out.get("start").is_some() {
                        self.plan_start_drop(n);
                    }
                    Some(match room {
                        true => cut_refused(),
                        false => format!("{} {}", cut_refused(), no_room()),
                    })
                }
                // The plan as a release before this one wrote it, cut: the
                // issue is told so, as that release told it, and nothing
                // starts on it.
                DraftCheck::Gone(Planned::There) => {
                    self.plan_start_drop(n);
                    let (title, body) =
                        update_text(s(&out, "/update/title"), s(&out, "/update/body"));
                    let _ = std::fs::write(self.st(n, ".over"), text_sum(&title, &body));
                    log.push(format!("planning #{n}: {CUT_THERE}"));
                    let there = format!("{APPLY_READY} {CUT_THERE}");
                    let said = s(&out, "/text");
                    let old = said.find("\n\n<details>").map_or("", |at| &said[at..]);
                    return self.plan_end(n, &format!("{there}{old}"), false, false, log);
                }
                DraftCheck::Gone(changed) => return self.not_over(n, changed, log),
                DraftCheck::Refused(refused) => Some(refused.line()),
                DraftCheck::Unknown(why) => {
                    // No write, and no comment of its own either: the question
                    // of the turn asks, and the log says why the check could
                    // not answer for this document. The `update` goes with the
                    // document, so the next poll cannot reach the write either.
                    log.push(format!(
                        "WARN: the drafted plan of #{n} was not checked before its write ({why})"
                    ));
                    out = Value::Null;
                    None
                }
                DraftCheck::Unread => {
                    log.push(format!(
                        "WARN: #{n} could not be read before its plan was written; the next poll tries again"
                    ));
                    return false;
                }
            }
        } else {
            None
        };
        let mut refusal_kept = false;
        if comment.is_empty() && out.get("clear") == Some(&json!(true)) {
            // A clear draft whose text the check refuses is read again by
            // `plan_clear` through `made`, which holds its own refusal
            // and does not let the poll read it as anything but its reason, so
            // that is the one whose line is said: the pre-check asked the same
            // function of the same draft, and the rule is said once either way
            // and masked as every other planner-authored string that reaches
            // GitHub is, since it quotes the title the planner wrote.
            // An operational reason (`plan_clear` gives a few of them) is for
            // the log, as it was before this check.
            match self.plan_clear(n, &p, &out) {
                Ok(next) => {
                    out = next;
                    why = None;
                }
                Err(reason) => {
                    // The plan's text stays on the issue and nothing of it is
                    // kept for a later poll: the outcome goes back to what the
                    // console wrote, and the person is told which rule the
                    // draft failed. The turn's own text and its boxes are still
                    // what the console asked for, so the tick that led here is
                    // not lost.
                    out = kept.clone();
                    // The pre-check above refused this draft too, and both
                    // read the same `made`, so their lines are one line; the
                    // reason is taken either way, since `plan_clear` is the
                    // guard that read the draft with the issue before it.
                    let text = why.take().unwrap_or(reason);
                    if says_refusal(&text) {
                        why = Some(text.clone());
                        // Kept before it is said: the comment is journaled
                        // once posted, so a keep that failed after it would
                        // leave the next poll to post it again.
                        if self.keep_refusal(n, &kept, log).is_none() {
                            return false;
                        }
                        refusal_kept = true;
                        if !self.say(n, &question::q_clean(&text, 4000), log) {
                            log.push(format!(
                                "WARN: the refusal of the drafted plan of #{n} could not be posted; the next poll tries again"
                            ));
                            return false;
                        }
                    }
                    log.push(format!("planning #{n} asks: {text}"));
                }
            }
        }
        // A draft whose text says nothing of the issue writes nothing, whether
        // it was kept for the tick or for a start with no open points: the
        // issue keeps its text, the session stays open, and the only answer
        // that changes anything is a reply that changes the plan. The question
        // of the turn is asked of the document the runner made. The rule is said
        // once, in the comment above, so the document's own question holds
        // nothing of it and no box: the tick this refusal stopped is gone.
        if comment.is_empty() && why.is_some() {
            let said = question::q_clean(why.as_deref().unwrap(), 4000);
            log.push(format!("planning #{n} asks: {said}"));
            // The console's own document, restored before the refusal is said:
            // see `keep_refusal`. The clear route above kept it already.
            if !refusal_kept && self.keep_refusal(n, &kept, log).is_none() {
                return false;
            }
            out = refused_document(&said, out.get("session"));
        }
        let given: Vec<&str> = out
            .get("filed")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        // One reading of the site for the whole list the turn filed. An
        // address whose reading may have failed is not read: nothing the
        // turn filed is judged or removed over it, the document stands
        // untouched, and the next poll reads again. The wait is counted,
        // as the collect counts its wait, and has the same bound: the
        // person is left no issue that reads nothing. At the bound the
        // question goes up with one line saying the reading failed; the
        // files stay and the labels are passed on as any ask passes them.
        let ask = AskWords {
            turns,
            comment,
            failed,
        };
        let owned: Vec<String> = given.iter().map(|u| u.to_string()).collect();
        let read = self.named(&owned);
        if Self::any_unread(&read) {
            log.push(format!(
                "WARN: the site could not read the addresses the plan of #{n} filed; the next poll tries again"
            ));
            let Some(bound) = self.wait_poll(n) else {
                return false;
            };
            if !bound {
                return false;
            }
            log.push(format!(
                "planning #{n}: the site read no answer of the filed addresses in {WAIT_POLLS} polls; the question is posted with its files kept"
            ));
            return self.plan_ask(n, &out, &Self::unread_line(&owned), &ask, log);
        }
        let mut filed: Vec<&str> = given
            .into_iter()
            .zip(read)
            .filter(|(_, read)| {
                matches!(read, crate::apply::LinkRead::Named(named)
                    if ticket_number(&named.item).is_some())
            })
            .map(|(u, _)| u)
            .collect();
        filed.sort_unstable();
        filed.dedup();
        let what = filed.join(", ");
        // A start kept for a write is credited again before `plan_update`
        // keeps the record or edits the issue: what stood when the plan was
        // written down for the poll must stand at the write too. A start
        // that credits nothing goes with the record beside it; the issue
        // keeps the text an earlier poll wrote and the session asks.
        let mut refused = false;
        if let Some(x) = out.get("start") {
            if let Err(reason) = self.plan_start_credit(n, text(x, "by")) {
                self.plan_start_drop(n);
                log.push(format!("planning #{n} asks: {reason}"));
                refused = true;
            }
        }
        if refused {
            out = kept.clone();
            // The write goes with the start it was kept on: what the issue
            // keeps is the text an earlier poll wrote, and the next poll
            // finds a document that asks, not one that waits to write.
            if let Some(o) = out.as_object_mut() {
                o.remove("start");
                o.remove("update");
            }
            if !self.outcome_said(n, &out) {
                log.push(format!(
                    "WARN: the outcome of #{n} could not be kept after its plan start was refused; the next poll tries again"
                ));
                return false;
            }
        } else if let (Some(title), Some(body)) = (
            out.pointer("/update/title").and_then(Value::as_str),
            out.pointer("/update/body").and_then(Value::as_str),
        ) {
            // An outcome kept by a release before this one has no `replaced`:
            // its text quotes the replaced text after its words.
            let text = s(&out, "/text");
            let replaced = match s(&out, "/update/replaced") {
                "" => text.find("\n\n<details>").map_or("", |at| &text[at + 2..]),
                replaced => replaced,
            };
            let said = Said { text, replaced };
            return self.plan_update(n, title, body, &said, out.get("start"), log);
        }
        let mut line = if what.is_empty() {
            String::new()
        } else {
            format!("Filed in this turn: {what}")
        };
        let cut = match out.get(CUT_MARK) {
            Some(v) if *v == json!(true) => Some(CUT_ASKED.to_string()),
            Some(v) if *v == json!(NO_ROOM) => Some(format!("{CUT_ASKED} {}", no_room())),
            _ => None,
        };
        if let Some(cut) = cut.filter(|_| ask.comment.is_empty()) {
            line = if line.is_empty() {
                cut
            } else {
                format!("{line}\n\n{cut}")
            };
        }
        self.plan_ask(n, &out, &line, &ask, log)
    }

    /// The turn's outcome kept without **Update this issue** when the issue
    /// cannot hold its draft whole, marked for its question to say why. It is
    /// kept before the options go on record, so the boxes the question shows
    /// and the ones an answer is read by are the same list, numbered alike.
    /// False when it could not be kept, for the next poll to try again.
    fn cut_offer(&mut self, n: u64, log: &mut Vec<String>) -> bool {
        let mut out = self.outcome(n);
        let offers = |o: &Value| s(o, "/label") == tehas_core::plan::UPDATE;
        let options = out.pointer("/question/options").and_then(Value::as_array);
        if !options.is_some_and(|o| o.iter().any(offers)) {
            return true;
        }
        let mark = match self.would_cut(n) {
            Some(Fits::Cut) => json!(true),
            Some(Fits::NoRoom) => json!(NO_ROOM),
            Some(Fits::Whole) => return true,
            None => {
                log.push(format!(
                    "WARN: #{n} could not be read before its plan was shown, so its question does not say whether the plan would be cut"
                ));
                return true;
            }
        };
        if let Some(o) = out
            .pointer_mut("/question/options")
            .and_then(Value::as_array_mut)
        {
            o.retain(|x| !offers(x));
        }
        // The sentence that offers it as `1` goes with it: `1` would now name
        // no box, and be read as a reply in words.
        let asked = tehas_core::plan::unoffered(s(&out, "/question/question"));
        out["question"]["question"] = json!(asked);
        out[CUT_MARK] = mark;
        if !self.outcome_said(n, &out) {
            log.push(format!(
                "WARN: the outcome of #{n} could not be kept without the tick that would cut its plan; the next poll tries again"
            ));
            return false;
        }
        true
    }

    /// Whether the issue, as it is now, would hold the kept draft cut, and
    /// whether its own block leaves room for any plan. None when the issue
    /// could not be read. With no draft there is nothing to say.
    fn would_cut(&mut self, n: u64) -> Option<Fits> {
        let Some(draft) = std::fs::read_to_string(self.keep(n).join("draft.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        else {
            return Some(Fits::Whole);
        };
        let now = self.plan_ticket(n)?;
        let was = json!({"title": now.digest.title, "body": now.text});
        let (title, body) = text_over(&draft, &was);
        let block = draft.get("block").and_then(Value::as_str);
        Some(
            match holds_whole(&body, &text_of(draft.get("spec"))) && title_fits(&title) {
                true => Fits::Whole,
                false if no_room_under(block, &text_of(draft.get("spec")), &now.text) => {
                    Fits::NoRoom
                }
                false => Fits::Cut,
            },
        )
    }

    /// The ask of a posted turn: the turn's question on the issue when
    /// none stands yet, the labels carried from planning to question, and
    /// the record kept posted. True when the ask stands; false with the
    /// reason in the log, for the next poll to try again.
    fn plan_ask(
        &mut self,
        n: u64,
        out: &Doc,
        line: &str,
        ask: &AskWords,
        log: &mut Vec<String>,
    ) -> bool {
        if ask.comment.is_empty() {
            let Some(id) = self.post_question(n, ask.turns, out, line, log) else {
                log.push(format!(
                    "WARN: the planning turn of #{n} could not be posted; the next poll tries again"
                ));
                return false;
            };
            match self.store_try(
                3,
                &Verb::QuestionReasked {
                    issue: n,
                    id: id.clone(),
                    kind: "plan".into(),
                    offers: None,
                },
            ) {
                Ok(v) => self.raise_asked(n, &v.to_string(), log),
                Err(f) => {
                    log.push(format!(
                        "WARN: the record of #{n} could not be updated after its question was posted ({})",
                        word(&f)
                    ));
                    return false;
                }
            }
        }
        let mut flags = vec![
            ("--remove-label", crate::read::queue_shapes::PLANNING),
            ("--add-label", crate::read::queue_shapes::QUESTION),
        ];
        if ask.failed {
            flags.push(("--add-label", "needs-human-attention"));
        }
        if !self.edit_labels(n, &flags, log) {
            log.push(format!("WARN: the labels of #{n} could not be changed after its question was posted; the next poll tries again"));
            return false;
        }
        if let Err(f) = self.calls.store(&Verb::PlanEndPosted { issue: n }) {
            log.push(format!(
                "WARN: the record of #{n} could not be updated ({})",
                word(&f)
            ));
            return false;
        }
        let _ = std::fs::remove_file(self.st(n, ".out"));
        true
    }

    /// The console's own document `kept` put back into the outcome file, so a
    /// later poll answers that instead of the refused draft and does not say
    /// the rule twice. `None`, with the cause in the log, when the keep did not
    /// land; the caller ends its turn then, since a poll that cannot keep the
    /// refusal must post nothing of it.
    fn keep_refusal(&self, n: u64, kept: &Value, log: &mut Vec<String>) -> Option<()> {
        match self.outcome_kept(n, kept) {
            Ok(()) => Some(()),
            Err(why) => {
                log.push(format!(
                    "WARN: the refusal of the drafted plan of #{n} could not be kept ({why}); the next poll tries again"
                ));
                None
            }
        }
    }

    /// What the check of #1210 says about the `update` of `out`, read from the
    /// draft kept beside the session. The draft is what [`tehas_core::plan`]
    /// checks, so the tick and a plan with no open points are one check, and
    /// the rule a person reads is `Refused::line`. This pre-check is not the
    /// gate: `made` still refuses the same draft at the write. `plan_clear`
    /// asks `made` of the same draft earlier in the same poll, and when it
    /// refuses, the outcome this reads holds no `update` at all.
    ///
    /// The document is the draft's when the draft makes the same text of the
    /// issue, as the site is given it: whole or cut, with the issue's block or
    /// without. Where no write would go over the issue, as the plan is there or
    /// somebody changed the text, the title and the block are the document's
    /// own, and `plan_write` says how it ends.
    fn draft_refused(&mut self, n: u64, out: &Value) -> DraftCheck {
        // A draft this poll cannot read is no answer: the write would go
        // unchecked, so the `update` does not happen.
        let Some(draft) = std::fs::read_to_string(self.keep(n).join("draft.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        else {
            return DraftCheck::Unknown("no drafted plan is kept for it".to_string());
        };
        let Some(now) = self.plan_ticket(n) else {
            return DraftCheck::Unread;
        };
        let kept = json!({"title": s(out, "/update/title"), "body": s(out, "/update/body")});
        let (title, body) = update_text(s(&kept, "/title"), s(&kept, "/body"));
        let goes = self.plan_goes(n, &now, &text_sum(&title, &body));
        let was = match goes {
            Ok(_) => json!({"title": now.digest.title, "body": now.text}),
            Err(_) => kept,
        };
        let (its_title, its_body) = text_over(&draft, &was);
        let whole = holds_whole(&its_body, &text_of(draft.get("spec"))) && title_fits(&its_title);
        let block = draft.get("block").and_then(Value::as_str);
        let room = !no_room_under(block, &text_of(draft.get("spec")), s(&was, "/body"));
        let (its_title, its_body) = update_text(&its_title, &its_body);
        // A title is the same with a space at its end, as in `text_sum`.
        if (its_title.trim(), &its_body) != (title.trim(), &body) {
            return DraftCheck::Unknown("the kept draft does not make its text".to_string());
        }
        match (checked(&draft), goes) {
            (Err(refused), _) => DraftCheck::Refused(refused),
            // Cut, and nothing would be written anyway: say what is so.
            (
                Ok(()),
                Err(gone @ (Planned::There | Planned::Changed | Planned::Maybe | Planned::Unknown)),
            ) if !whole => DraftCheck::Gone(gone),
            (Ok(()), _) => DraftCheck::Write { whole, room },
        }
    }

    /// A drafted plan with no open points, in a plan session: the outcome that
    /// makes it the issue's text and starts it, kept for the poll that writes
    /// it, or why this one asks as any other does. What is decided here is
    /// decided once: a poll that fails after it writes the outcome it left.
    /// The turn's text and the planner's fields come from a container, so
    /// nothing here reads them for who may start: only `clear` on the
    /// console's own document, the session on record and the label events.
    fn plan_clear(&mut self, n: u64, p: &Value, out: &Value) -> Result<Value, String> {
        if text(p, "label") != PLAN {
            return Err("its label is not the one a person plans with".into());
        }
        // The millwright steered this plan: its text is not what a person's
        // label and answers asked for.
        let answers = p.get("answers").and_then(Value::as_array);
        if answers.is_none_or(|a| a.iter().any(|x| x.get("millwright") == Some(&json!(true)))) {
            return Err("the millwright answered in this session".into());
        }
        if self.host.refused_labels.iter().any(|l| l == "tehas:plan") {
            return Err("the label tehas:plan is not the one pinned in state/labels".into());
        }
        let by = text(p, "by").to_string();
        // The poll's own judged read of the label events: a REST read of
        // them, which names no ids, grants nothing.
        let credited = self.plan_start_credit(n, &by)?;
        // The issue on the tickets port, its whole text among them: a cut
        // text would give `made` and the sum below the wrong base.
        let t = match (super::ticket(n), self.ports.as_mut()) {
            (Some(key), Some(h)) => h
                .tickets
                .ticket(&key, whole_read(), None)
                .map_err(|_| "the issue could not be read".to_string()),
            _ => Err("the issue could not be read".to_string()),
        }?;
        if t.digest.state != tehas_ports::TicketState::Open {
            return Err("the issue is not open".into());
        }
        // The decision is on the marks, never the site's label names
        // (Decided 130). A word the wiring does not know reads as the mark
        // it stands for being on, as a read that answered no labels did.
        let ready = (self.mark_of)("tehas:ready");
        if ready.is_none_or(|m| t.digest.marks.contains(&m)) {
            return Err("it carries `tehas:ready`, which approves the text it replaces".into());
        }
        let was = json!({"title": t.digest.title, "body": t.text});
        let draft = std::fs::read_to_string(self.keep(n).join("draft.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .ok_or("no drafted plan is kept")?;
        // The title and the text the plan would put on the issue are what
        // `made` reads, so a draft that says nothing of the issue is refused
        // here too, before the start is kept or a cycle credited: it asks,
        // with the rule the draft failed in the comment a person reads.
        // The turn's own text is not posted for a plan with no open points:
        // its sentence that the mask changed the request is kept, in tehas's
        // own words.
        let said = format!("This issue now holds the plan, which has no open points. A cycle starts on @{by}'s `tehas:plan` when there is room. Take `tehas:ready` off to stop it.");
        let said = if s(out, "/text").contains(tehas_core::plan::MASKED_OPENS) {
            format!("{said}\n\n{}", tehas_core::plan::MASKED_SAID)
        } else {
            said
        };
        let plan = made(&draft, &was, &said)
            // The reason a person reads, so the line the poll logs and the line
            // the poll posts say which rule the draft failed.
            .map_err(|refused| refused.line())?;
        // Work starts on a whole plan alone: a person reads one that is cut.
        if !plan.whole || !title_fits(&plan.title) {
            return Err(CUT.into());
        }
        // The body the issue is about to hold, the person's spec block on top
        // of it. The two checks below ask this text, the one GitHub will hold:
        // `tehas:plan` approves the links it names, and the bot's `tehas:ready`
        // is later matched against the sum of it.
        let body = plan.body;
        // tehas:plan approved the brief's links; the planner cannot add one.
        let approved = link_list(text(p, "brief"));
        if link_list(&body).iter().any(|l| !approved.contains(l)) {
            return Err("the plan links an attachment the issue did not".into());
        }
        // The outcome keeps the draft's own text, so a retry checks it against
        // the draft as this poll did; `plan_update` masks it at the write, and
        // binds the start to the text that write puts on the issue.
        let (title, masked) = update_text(&plan.title, &body);
        let sum = plan_sum(&json!({"title": title, "body": masked}));
        let update = json!({"title": plan.title, "body": body, "replaced": plan.replaced});
        let next = json!({"session": out.get("session"), "text": plan.text, "question": null,
            "update": update,
            "start": {"by": by, "sum": sum, "event": credited.event_id()}});
        if !self.outcome_said(n, &next) {
            return Err("the plan could not be kept for the next poll".into());
        }
        Ok(next)
    }

    /// The person's plan application a plan's start rests on, as the
    /// poll's judged read of the label events stands now: credited, of the
    /// account the session records, and whole. `plan_clear` asks it before
    /// it keeps an outcome; a retry asks it again before it keeps the
    /// record or writes.
    fn plan_start_credit(&self, n: u64, by: &str) -> Result<Credited, String> {
        let credited = self
            .credits
            .as_ref()
            .and_then(|c| match c.last_application(n, GrantLabel::Plan) {
                Credit::Credited(c) => Some(c),
                Credit::Not(_) => None,
            })
            .filter(|c| !by.is_empty() && c.by() == by)
            .ok_or_else(|| format!("no allowed person's `tehas:plan` names '{by}'"))?;
        // Whole: the veto of the ready label in `plan_clear` asks the same
        // judged read, and a label list that was not read whole could be
        // missing that label. A start rests on a list the poll saw all of.
        if !self.credits.as_ref().is_some_and(|c| c.labels_whole(n)) {
            return Err("the issue's labels could not be read whole".into());
        }
        Ok(credited)
    }

    /// The record that lets the bot's tehas:ready start this one issue: the
    /// account it is credited to, the sum of the text it binds and the id
    /// of the label event it rests on. Only the tehas user's, as a turn's
    /// other files are.
    fn plan_start_keep(&self, n: u64, start: &Value) -> bool {
        let file = plan_start_file(&self.home, n);
        let kept = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| {
                write_atomic(
                    &file,
                    format!("{start}\n").as_bytes(),
                    0o600,
                    &Temp::Predictable,
                )
            });
        kept.is_ok()
    }

    /// The record is spent: its start began, or it was refused.
    pub(super) fn plan_start_drop(&self, n: u64) {
        let _ = std::fs::remove_file(plan_start_file(&self.home, n));
    }

    /// Whether the record of a planned start still names the one application
    /// its start was kept on: the event the decision read is what the file
    /// holds. A record that names none, or another, starts nothing.
    pub(super) fn planned_start_stands(&self, n: u64, event: &str) -> bool {
        crate::read::host::plan_start(&self.home, n)
            .and_then(|f| f.get("event").and_then(Value::as_str).map(str::to_string))
            .is_some_and(|e| e == event)
    }

    /// plan_update: a drafted plan the operator chose, or one that needed no
    /// choice, becomes the issue's text, and the session is over. Writing it
    /// again is harmless, so a poll that fails halfway is repeated whole. With
    /// `start` the record comes first, so `tehas:ready` is never on with
    /// nothing behind it, and the label goes on in the one change that takes
    /// the session's off.
    pub(super) fn plan_update(
        &mut self,
        n: u64,
        title: &str,
        body: &str,
        said: &Said,
        start: Option<&Value>,
        log: &mut Vec<String>,
    ) -> bool {
        let (title, body) = update_text(title, body);
        // The record binds the text this write puts there, not the sum an
        // earlier poll kept beside it.
        let start = start.map(|x| {
            let mut x = x.clone();
            x["sum"] = json!(plan_sum(&json!({"title": title, "body": body})));
            x
        });
        let start = start.as_ref();
        if start.is_some_and(|x| !self.plan_start_keep(n, x)) {
            log.push(format!(
                "WARN: the start of the plan of #{n} could not be kept; the next poll tries again"
            ));
            return false;
        }
        match self.plan_write(n, title, &body) {
            Planned::There => {}
            Planned::Held(hold) => {
                self.held(n, "its plan", &hold, log);
                return false;
            }
            Planned::Not => {
                log.push(format!(
                    "WARN: the plan could not be written onto #{n}; the next poll tries again"
                ));
                return false;
            }
            changed @ (Planned::Changed | Planned::Maybe | Planned::Unknown) => {
                return self.not_over(n, changed, log);
            }
            Planned::NoPlan(back) => return self.no_plan(n, back, said.replaced, log),
        }
        let said = said.text;
        let Some(by) = start.map(|x| text(x, "by")) else {
            return self.plan_end(n, said, false, false, log);
        };
        log.push(format!(
            "planning #{n}: no open points, the plan starts on {by}'s tehas:plan"
        ));
        // The poll plan_close asks for is the one that starts it, now and not
        // at the next timer.
        self.plan_wind_up(n, said, false, false, true, log)
    }

    /// The end of a session whose plan was written but did not read back as
    /// written: nothing starts, nothing is written again, and the person is
    /// given the text the plan replaced.
    fn no_plan(&mut self, n: u64, back: Back, replaced: &str, log: &mut Vec<String>) -> bool {
        self.plan_start_drop(n);
        let (why, said) = back.words();
        log.push(format!(
            "planning #{n}: {why}, so it holds no plan: nothing starts and nothing is written again"
        ));
        // A new session plans from the issue as it is: one that holds the
        // plan, or a part of it, is put back first.
        let said = match (back, replaced.is_empty()) {
            (Back::Unseen, _) => plan_anew(said),
            (_, true) => plan_back(said, "the title and the text it replaced"),
            (_, false) => plan_back(said, "the title and the text it replaced, quoted below"),
        };
        let said = if replaced.is_empty() {
            said
        } else {
            format!("{said}\n\n{replaced}")
        };
        self.plan_end(n, &said, false, true, log)
    }

    /// The end of a session whose plan is not written as its issue's text
    /// was changed after the session read it, or no record says which text
    /// that was: nothing starts, and the person is told how to plan anew.
    fn not_over(&mut self, n: u64, changed: Planned, log: &mut Vec<String>) -> bool {
        self.plan_start_drop(n);
        let (why, said) = match changed {
            Planned::Changed => (
                "its text was changed after the plan's session read it",
                NOT_OVER,
            ),
            Planned::Maybe => (
                "its text is neither what the plan's session read nor the plan, after a write of the plan that got no answer",
                NOT_SURE,
            ),
            _ => (
                "no record says which text the plan was made from (the factory was updated or stopped as the session began)",
                NOT_KNOWN,
            ),
        };
        log.push(format!(
            "planning #{n}: {why}, so the plan is not written over it; `{}` on the issue plans anew from the text as it is",
            crate::read::queue_shapes::PLAN
        ));
        self.plan_end(n, &plan_anew(said), false, true, log)
    }

    /// post_question: the turn's text, then its question comment, and the
    /// id of that. The boxes sit in a comment of their own: GitHub saves a
    /// tick on the wrong box, or not at all, in some comments that hold a
    /// long plan.
    fn post_question(
        &mut self,
        n: u64,
        turn: u64,
        out: &Value,
        line: &str,
        log: &mut Vec<String>,
    ) -> Option<String> {
        if !out.is_object() {
            return None;
        }
        let words = question::turn_text(s(out, "/text"));
        if !words.is_empty() {
            if !self.say(n, &words, log) {
                return None;
            }
            self.plan_text_said(n, out);
        }
        // The document of the refusal is what the person is left with: the
        // line of the rule as its text, and no `update` for a later poll to
        // write. The question of a refusal is asked of a reply, not of a tick
        // (the tick of Update this issue is the write the refusal stopped, and
        // the person has just read the rule in the comment above this one), so
        // it holds no boxes. The console's own question for a draft it only
        // shows is left as it stands: it holds no `update`, so it asks nothing
        // a refusal has stopped.
        let refused = is_refusal(out);
        let rest = if refused {
            json!({"session": out.get("session"), "text": s(out, "/text"),
                   "question": {"question": "", "options": []}})
        } else {
            out.clone()
        };
        let body = q_render(n, turn, &rest, line);
        self.question_post(n, &body).map(|id| id.to_string())
    }

    /// The outcome without its text, so a poll that posts the question again
    /// does not say the plan twice. False when the file could not be written.
    pub(super) fn plan_text_said(&self, n: u64, out: &Value) -> bool {
        let mut rest = out.clone();
        rest["text"] = json!("");
        self.outcome_said(n, &rest)
    }

    /// The outcome kept as `doc` holds it, apart from its `text`, which is
    /// read as a string. False is "this turn's outcome is not on disk", which
    /// every caller answers by ending its turn: the next poll answers what the
    /// file still holds.
    fn outcome_said(&self, n: u64, doc: &Value) -> bool {
        self.outcome_kept(n, doc).is_ok()
    }

    /// The keep behind `outcome_said`, with the cause of a failure that did not
    /// land: which write it was, and what the system said of it. The document
    /// is written whole to a sibling of `.out` and moved into place, so a poll
    /// that reads it sees one document or the other; a turn killed between the
    /// two leaves the sibling behind, and the next keep takes the name back
    /// from it. A `doc` that is no object at all keeps only its session, so
    /// what a poll writes back always reads as an outcome.
    fn outcome_kept(&self, n: u64, doc: &Value) -> Result<(), String> {
        let new = self.st(n, ".out.new");
        let doc = if doc.is_object() {
            let mut kept = doc.clone();
            kept["text"] = json!(text_of(doc.get("text")));
            kept
        } else {
            json!({"session": doc.get("session")})
        };
        let moved = write_atomic(
            &self.st(n, ".out"),
            format!("{doc}\n").as_bytes(),
            0o644,
            &Temp::Predictable,
        );
        // The name of the sibling that failed, not a path a person has to
        // read off the log to find the mount.
        let name = new
            .file_name()
            .map_or(String::new(), |s| s.to_string_lossy().into_owned());
        moved.map_err(|e| format!("{name}: {e}"))
    }

    /// plan_end: the planning labels off, the session closed, then said. A
    /// lost session is closed before it is said, so it is said once.
    pub(super) fn plan_end(
        &mut self,
        n: u64,
        said: &str,
        lost: bool,
        hand: bool,
        log: &mut Vec<String>,
    ) -> bool {
        self.plan_wind_up(n, said, lost, hand, false, log)
    }

    /// plan_end, with `ready` also putting tehas:ready on.
    fn plan_wind_up(
        &mut self,
        n: u64,
        said: &str,
        lost: bool,
        hand: bool,
        ready: bool,
        log: &mut Vec<String>,
    ) -> bool {
        let person = if hand {
            "--add-label"
        } else {
            "--remove-label"
        };
        let mut flags = vec![
            ("--remove-label", "tehas:question"),
            ("--remove-label", "tehas:planning"),
            ("--remove-label", "tehas:plan"),
            (person, "needs-human-attention"),
        ];
        if ready {
            flags.push(("--add-label", "tehas:ready"));
        }
        if !self.edit_labels(n, &flags, log) {
            log.push(format!(
                "WARN: could not take the planning labels off #{n}, so its session is not ended yet"
            ));
            return false;
        }
        if !self.plan_close(n, log) {
            if lost {
                return false;
            }
            self.say(n, &written(said), log);
            return true;
        }
        self.plans_ended.push(n);
        self.say(n, &written(said), log);
        log.push(format!("planning #{n} ended"));
        true
    }

    /// The issue's state as the tickets port answers it, None when it did
    /// not answer.
    pub(super) fn issue_state(&mut self, n: u64) -> Option<tehas_ports::TicketState> {
        self.issue_digest(n).map(|d| d.state)
    }

    fn issue_digest(&mut self, n: u64) -> Option<tehas_ports::TicketDigest> {
        let key = super::ticket(n)?;
        let h = self.ports.as_mut()?;
        h.tickets.several(std::slice::from_ref(&key)).pop()?.1.ok()
    }

    /// Whether issue `n`, read closed by the poll, still reads closed now.
    /// Open now, or no answer, it says so with `kept`, what is kept.
    pub(super) fn closed_still(&mut self, n: u64, kept: &str, log: &mut Vec<String>) -> bool {
        match self.issue_state(n) {
            Some(tehas_ports::TicketState::Closed(_)) => true,
            Some(tehas_ports::TicketState::Open) => {
                log.push(log_line::skip(
                    n,
                    format!("its issue reads open now, so {kept}"),
                ));
                false
            }
            None => {
                log.push(format!(
                    "WARN: the state of #{n} could not be read, so {kept}; the next poll tries again"
                ));
                false
            }
        }
    }

    /// plan_close: the session ended on record, and its files gone.
    pub(super) fn plan_close(&mut self, n: u64, log: &mut Vec<String>) -> bool {
        if let Err(f) = self.calls.store(&Verb::PlanEndClosed { issue: n }) {
            log.push(format!(
                "WARN: the session of #{n} could not be ended on the state store ({}); the next poll tries again",
                word(&f)
            ));
            return false;
        }
        self.plan_files_rm(n);
        // What the session held, its issue and its room for planning, is free
        // for the poll after this one, now and not at the next timer: this
        // poll decided from what it read before the session ended.
        let _ = std::fs::write(Home::new(&self.home).state(State::DispatchAgain), "");
        self.asked_again = true;
        true
    }
}

/// The sandbox image as a planning turn's record names it.
#[derive(Debug, Default, PartialEq)]
struct ImageFacts {
    commit: String,
    id: String,
    built: String,
}

/// Reads `<tehas.rukas>|<tehas.rukas.images>|<id>|<created>`. A commit or id
/// of another shape is left out, and the time goes with the id; the
/// analytics program reads the time and leaves out one it cannot read.
fn image_facts(line: &str) -> ImageFacts {
    let hex = |s: &str| s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    let mut f = line.split('|');
    let commit = f.next().unwrap_or("");
    let _images = f.next();
    let id = f.next().unwrap_or("");
    let built = f.next().unwrap_or("");
    let mut out = ImageFacts::default();
    if (7..=40).contains(&commit.len()) && hex(commit) {
        out.commit = commit.to_string();
    }
    if id
        .strip_prefix("sha256:")
        .is_some_and(|h| h.len() == 64 && hex(h))
    {
        out.id = id.to_string();
        if built.len() <= 40 && !built.is_empty() && !built.starts_with('-') {
            out.built = built.to_string();
        }
    }
    out
}

/// The image of a turn: as it started, or, for a turn started before that
/// was noted, only the commit of the image as it ends, as before.
fn turn_image(at_start: Option<&str>, at_end: &str) -> ImageFacts {
    match at_start {
        Some(line) => image_facts(line.lines().next().unwrap_or("")),
        None => ImageFacts {
            commit: image_facts(at_end).commit,
            ..ImageFacts::default()
        },
    }
}

#[cfg(test)]
mod image_tests {
    use super::*;

    #[test]
    fn the_image_line_gives_commit_id_and_build_time() {
        let id = format!("sha256:{}", "e".repeat(64));
        assert_eq!(
            image_facts(&format!("abcdef1|1|{id}|2026-10-29T14:44:16.5Z")),
            ImageFacts {
                commit: "abcdef1".into(),
                id: id.clone(),
                built: "2026-10-29T14:44:16.5Z".into(),
            }
        );
        // An image built before the labels: no commit, still an id.
        assert_eq!(image_facts(&format!("||{id}|2026-10-29T14:44:16Z")).id, id);
        // The old two-field answer, and an id of another shape, give no id
        // and so no time.
        for line in [
            "abcdef1|1".to_string(),
            "abcdef1|1|sha256:short|2026-10-29T14:44:16Z".into(),
            format!("abcdef1|1|{}|2026-10-29T14:44:16Z", "e".repeat(64)),
            format!("abcdef1|1|sha256:{}|2026-10-29T14:44:16Z", "E".repeat(64)),
        ] {
            let f = image_facts(&line);
            assert_eq!(f.commit, "abcdef1", "{line}");
            assert!(f.id.is_empty() && f.built.is_empty(), "{line}");
        }
        assert_eq!(image_facts(&format!("xyz|1|{id}|-x")).built, "");
        assert_eq!(image_facts(""), ImageFacts::default());
    }

    #[test]
    fn a_turn_names_the_image_it_started_in() {
        let a = format!("abcdef1|1|sha256:{}|2026-10-29T14:44:16Z", "e".repeat(64));
        let b = format!("1234567|1|sha256:{}|2026-10-29T15:00:00Z", "f".repeat(64));
        assert_eq!(turn_image(Some(&format!("{a}\n")), &b), image_facts(&a));
        // Noted, but docker did not answer: nothing, not the image as it ends.
        assert_eq!(turn_image(Some(""), &b), ImageFacts::default());
        // A turn started before the image was noted: the commit only.
        assert_eq!(
            turn_image(None, &b),
            ImageFacts {
                commit: "1234567".into(),
                ..ImageFacts::default()
            }
        );
    }
}

#[cfg(test)]
mod disarm_tests {
    use super::*;

    #[test]
    fn update_text_masks_and_cuts_the_title_to_what_github_holds() {
        let long = format!("feat: 10.{}.2.3 {}", 1, "x".repeat(400));
        let (title, body) = update_text(&long, "Use API_KEY=hunter2word.");
        assert!(title.starts_with("feat: [private address] x"), "{title}");
        assert_eq!(title.chars().count(), 256);
        assert_eq!(body, "Use API_KEY=***");
    }

    #[test]
    fn update_text_masks_what_it_writes_as_it_will_stand() {
        let token = format!("ghp_{}", "Q".repeat(36));
        for (c, within) in tehas_core::testing::spread(&token) {
            let (title, body) = update_text(&format!("feat: {within}"), &format!("Use {within}."));
            for text in [title, body] {
                assert!(!text.contains("QQQQ"), "{c:?}: {text}");
                assert!(text.contains("***"), "{c:?}: {text}");
            }
        }
    }
}
