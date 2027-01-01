//! The poll's finish step (#1665, part 2 of #1131): a person or the millwright
//! asks on the issue for the factory to open the draft pull request of a
//! stopped cycle, and the poll runs `tehas-cycle finish` for it.
//!
//! The ask is a comment that starts with
//! `<!-- tehas:millwright issue=<n> action=finish -->`, the reason after it,
//! and then the label `tehas:finish`, applied by the comment's author within
//! ten minutes of it. An allowed labeller may ask. The millwright may ask
//! when a person approved a cycle of the issue, the text is the text they
//! approved, and nobody outside the list changed it since. An ask from anyone
//! else is ignored and the label stays.
//!
//! The step takes no slot and starts no agent and no cycle. Whatever the
//! answer, the label comes off first, so a finish is run once for one ask, and
//! the issue is told: the draft's URL, or the one line of why not. The line the
//! poll logs is the record: `finish #<n>: ...` in `dispatch.log`, which
//! `factory_decisions` answers.

use crate::decide::{base_approver, base_stands, record_base, Halt};
use crate::read::comments::UNNAMED;
use crate::settings::account;
use crate::snapshot::{Account, Approval, Base, Doubt};
use crate::Settings;
use serde_json::Value;
use std::collections::BTreeMap;
use tehas_core::call::Ran;
use tehas_core::credit::{Credit, Credits, GrantLabel, Why};
use tehas_core::events::{
    edit_history_unjudged_of, edit_history_unread, edit_holds, first_unallowed_rename, label_state,
    EditRecord, Event, Events, LabelState,
};
use tehas_core::hold::{Held, HELD_ACCOUNT};
use tehas_core::log_line;
use tehas_core::text::disarm;
use tehas_core::time::from_iso;
use tehas_ports::{BlueprintNo, FinishMarker, FinishResult, Marker};

/// The label of the ask.
pub const LABEL: &str = "tehas:finish";
/// How long before the label its comment may be written.
const WINDOW: i64 = 600;
/// The most asks one poll runs. The rest wait for the next poll.
pub const PER_POLL: usize = 3;
/// The reason is cut to this many characters before it is passed on.
const REASON_MAX: usize = 2000;
/// A reason in the poll's log line is cut to this many characters.
const LINE_MAX: usize = 200;
/// The ask waits on this: its label stays and nothing is written.
const NO_EDITOR: &str = "who edited its comment could not be read; a person takes the label off, writes the reason in a new comment and asks for the finish again";

/// So does this one: the site gave the comment's account without a user id.
const NO_ID: &str = "its comment came without the user id of its account, so it does not count; `tehas update` gives it only where it brings a newer adapter, else a person takes the label off, writes the reason in a new comment and asks for the finish again";

/// That no comment gives the ask its reason, in the words the issue is told.
fn none_written(who: &str, mark: &str) -> String {
    format!("no comment of {who} that starts with `{mark}` was written in the ten minutes before the label")
}

/// The comment's first line.
pub fn marker(n: u64) -> String {
    format!("<!-- tehas:millwright issue={n} action=finish -->")
}

/// The issues of the snapshot that carry the label, by number.
pub fn asked(snap: &Value) -> Vec<u64> {
    let mut out: Vec<u64> = snap
        .get("issues")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter(|(_, i)| {
            i.pointer("/work/labels")
                .and_then(Value::as_array)
                .is_some_and(|l| l.iter().any(|x| x["name"] == LABEL))
        })
        .filter_map(|(n, _)| n.parse().ok())
        .collect();
    out.sort_unstable();
    out
}

/// Who applied the label and how they may ask, or the line that ignores the
/// ask: the label of an account outside the list that is not the millwright,
/// or one the events say was taken off since.
fn asker(
    credits: &Credits,
    n: u64,
    ev: &[Event],
) -> Result<(String, String, &'static str), String> {
    if let LabelState::Unlabeled { actor, .. } = label_state(ev, LABEL) {
        let by = if actor.is_empty() { "unknown" } else { &actor };
        return Err(format!(
            "ignore #{n}: {LABEL} was taken off by '{by}' since it was applied"
        ));
    }
    let why = match credits.standing(n, GrantLabel::Finish) {
        Credit::Credited(c) => {
            return Ok((c.by().to_string(), tehas_core::time::iso(c.at()), "label"))
        }
        Credit::Not(why) => why,
    };
    // The millwright is the factory's own login unless a second app is
    // named: its ask is the millwright's either way.
    if matches!(why, Why::Millwright | Why::Factory) {
        if let Some((who, at)) = credits.millwright_applier(n, GrantLabel::Finish) {
            return Ok((who, tehas_core::time::iso(at), "millwright"));
        }
    }
    let who = credits
        .applier(n, GrantLabel::Finish)
        .map(|(who, _)| who)
        .unwrap_or_else(|| label_state(ev, LABEL).actor().to_string());
    if !crate::decide::account_refusal(why, &who) {
        return Err(format!(
            "ignore #{n}: {LABEL} grants nothing: {}",
            crate::decide::refusal_words(why)
        ));
    }
    let who = if who.is_empty() { "unknown" } else { &who };
    Err(format!(
        "ignore #{n}: {LABEL} was applied by '{who}', not an allowed account"
    ))
}

/// The asks the step judges, in order, and the lines of those it ignores.
/// An ask is ignored on its label events before the poll's cap, so the label
/// of an account not allowed takes no turn of an allowed one. An ask whose
/// events cannot be read is kept: it waits.
pub fn counted(credits: &Credits, snap: &Value) -> (Vec<u64>, Vec<String>) {
    let mut asks = Vec::new();
    let mut ignored = Vec::new();
    for n in asked(snap) {
        if let Events::Read(ev) = Events::parse(&snap["issues"][n.to_string()]["events"]) {
            if let Err(line) = asker(credits, n, &ev) {
                ignored.push(line);
                continue;
            }
        }
        asks.push(n);
    }
    (asks, ignored)
}

/// Whether a person's label asks on `n`.
pub fn by_person(credits: &Credits, n: u64) -> bool {
    let asks = credits.standing(n, GrantLabel::Finish);
    matches!(asks, Credit::Credited(_))
}

/// Puts `list` in the order this poll takes its first `room` from: as it is
/// where all have room, else from a place on that the time of the poll says,
/// so that none waits behind the same others poll after poll.
fn go_round<T>(list: &mut [T], room: usize, now: i64) {
    if list.len() > room {
        list.rotate_left(tehas_core::hold_reads::place(now, list.len()));
    }
}

/// The asks the poll at `now` takes, at most [`PER_POLL`]: those of `persons`
/// before `others`. The last place goes round among all that are left, so asks
/// that wait, whoever made them, keep no other from its turn for good.
pub fn turns(mut persons: Vec<u64>, mut others: Vec<u64>, now: i64) -> Vec<u64> {
    go_round(&mut persons, PER_POLL, now);
    if !others.is_empty() && persons.len() >= PER_POLL {
        others.extend(persons.split_off(PER_POLL - 1));
    }
    go_round(&mut others, PER_POLL.saturating_sub(persons.len()), now);
    persons.extend(others);
    persons.truncate(PER_POLL);
    persons
}

/// What the step knows of one asked issue.
pub struct Ask {
    pub n: u64,
    pub events: Events,
    /// The issue's comments from the tickets port, `{"failed": true}` when
    /// the read failed.
    pub comments: Value,
    /// The edit record of the snapshot: title, body, lastEditedAt, editor.
    pub edit: Value,
    /// The accounts of its events and edits that do not count as the login
    /// they give, by the name the rules read.
    pub doubted: BTreeMap<String, Account>,
    /// approval-current shaped as the rules read it; Err when the store
    /// could not answer.
    pub approval: Result<Option<Value>, ()>,
    /// A cycle of it holds its lock, carries `tehas:running`, or starts in
    /// this poll.
    pub running: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Nothing changes: the line the poll logs.
    Ignore(String),
    Wait(String),
    /// The label comes off and the issue is told why.
    Refuse {
        by: String,
        why: String,
    },
    /// The finish runs. `at` is the moment the asker's label event says:
    /// the key of `ticket.acted`, which a consumer compares against its
    /// own record of the ask.
    Finish {
        by: String,
        how: &'static str,
        reason: String,
        at: String,
    },
}

fn s<'a>(v: &'a Value, p: &str) -> &'a str {
    v.pointer(p).and_then(Value::as_str).unwrap_or("")
}

/// The reason of the asker's newest marked comment in the window before the
/// label at `at`, or why there is none.
fn reason_of(a: &Ask, who: &str, at: &str) -> Result<String, String> {
    let Some(nodes) = a
        .comments
        .pointer("/data/repository/issue/comments/nodes")
        .and_then(Value::as_array)
    else {
        return Err(String::new());
    };
    let mark = marker(a.n);
    let since = from_iso(at).map(|t| t - WINDOW).unwrap_or(i64::MAX);
    let is = |l: &str| account(l).eq_ignore_ascii_case(account(who));
    let marked = nodes
        .iter()
        .filter(|c| {
            c["body"]
                .as_str()
                .is_some_and(|b| b.trim_start().starts_with(&mark))
        })
        .filter(|c| {
            let created = s(c, "/createdAt");
            created <= at && from_iso(created).is_some_and(|t| t >= since)
        });
    let made = |c: &Value| s(c, "/createdAt").to_string();
    let newest = marked
        .clone()
        .filter(|c| is(s(c, "/author/login")))
        .max_by(|x, y| made(x).cmp(&made(y)));
    // One with no id may be the asker's own: the ask waits, and nothing is said
    // of it on the issue.
    let no_id = |c: &Value, p: &str| s(c, p) == Doubt::NoId.word();
    let Some(c) = newest else {
        if marked
            .clone()
            .any(|c| is(s(c, "/author/claims")) && no_id(c, "/author/doubt"))
        {
            return Err(NO_ID.into());
        }
        return Err(none_written(who, &mark));
    };
    // Neither does an older reason stand in for a newer one that may be the
    // asker's.
    let newer = |x: &&Value| made(x) >= made(c);
    if no_id(c, "/editor/doubt")
        || (marked.clone().filter(newer))
            .any(|x| is(s(x, "/author/claims")) && no_id(x, "/author/doubt"))
    {
        return Err(NO_ID.into());
    }
    // The issue is told no more than of a comment that is not there: that an
    // account of the asker's name has another id is for the host's log alone.
    if is(s(c, "/editor/claims")) && s(c, "/editor/login") != UNNAMED {
        return Err(none_written(who, &mark));
    }
    let edited = s(c, "/lastEditedAt");
    let editor = c.pointer("/editor/login").and_then(Value::as_str);
    if edited <= at && editor == Some(UNNAMED) {
        return Err(NO_EDITOR.into());
    }
    if !edited.is_empty() && (edited > at || editor.is_some_and(|e| !is(e))) {
        return Err("its comment was edited after the label or by another account".into());
    }
    let body = c["body"].as_str().unwrap_or("").trim_start();
    let reason = body[mark.len()..].trim();
    if reason.is_empty() {
        return Err("its comment gives no reason after the marker".into());
    }
    // The log joins its lines, so it is given whole or not at all.
    let whole = tehas_core::mask::text_whole(reason, REASON_MAX, &|_| true);
    Ok(whole)
}

/// How the `clear` of a doubt ends where the ask is over and its label off.
pub(crate) const ASK_AGAIN: &str = "; once that is done, ask for the finish again";
/// The same where nothing makes the account count: a person's ask rests on no
/// approval.
const OWN_ASK: &str = "; a listed person's own ask for the finish runs it without that";

/// Whether `h` tells of a finish that was refused.
pub fn is_refusal(h: &Held) -> bool {
    h.clear.ends_with(ASK_AGAIN) || h.clear.ends_with(OWN_ASK)
}

/// What the log and the report say of the marked comments that do not count for
/// the login they name, one for each account.
fn uncounted(a: &Ask) -> Vec<Held> {
    let nodes = a.comments.pointer("/data/repository/issue/comments/nodes");
    let mark = marker(a.n);
    let mut out: Vec<Held> = Vec::new();
    for c in nodes.and_then(Value::as_array).into_iter().flatten() {
        if !s(c, "/body").trim_start().starts_with(&mark) {
            continue;
        }
        for who in ["/author", "/editor"] {
            let of = |k: &str| s(c, &format!("{who}/{k}"));
            // An editor who is not named has the ask's own words (`NO_EDITOR`).
            let doubt = Doubt::of(of("doubt")).filter(|d| *d != Doubt::NoEditor);
            let Some(doubt) = doubt else {
                continue;
            };
            let login = of("claims");
            let app = c.pointer(&format!("{who}/app")).and_then(Value::as_bool);
            let (why, clear) = doubt.says(login, app == Some(true));
            // With no id the ask waits as it is; else its label came off.
            let again = match doubt {
                Doubt::NoId => "; or a person takes the label off, writes the reason in a new comment and asks again",
                _ => ASK_AGAIN,
            };
            let held = Held {
                issue: a.n,
                why: HELD_ACCOUNT,
                text: format!("a finish comment of {login} is there and does not count: {why}"),
                clear: format!("{clear}{again}"),
            };
            if !out.contains(&held) {
                out.push(held);
            }
        }
    }
    out
}

/// What the log and the report say of a change since the approval the
/// millwright's ask rests on by an account that does not count as the login it
/// gives. The issue is told that its text was changed, and no more.
fn uncounted_change(c: &Settings, a: &Ask) -> Option<Held> {
    let base = record_base(a.approval.as_ref().ok()?.as_ref()?)?;
    let (since, approver) = (base["at"].as_str().unwrap_or(""), base_approver(&base));
    let allowed = |w: &str| c.allowed(w);
    let renamed = match &a.events {
        Events::Read(ev) => first_unallowed_rename(ev, since, approver, &allowed),
        _ => None,
    };
    let who = edit_holds(&a.edit, since, approver, &allowed).or(renamed)?;
    let who = a.doubted.get(&who)?;
    let login = who.claimed();
    let doubt = who.doubt?;
    let (why, clear) = doubt.says(login, who.app == Some(true));
    let again = match doubt {
        Doubt::NoId => OWN_ASK,
        _ => ASK_AGAIN,
    };
    Some(Held {
        issue: a.n,
        why: HELD_ACCOUNT,
        text: format!("an edit of {login} is there and does not count: {why}"),
        clear: format!("{clear}{again}"),
    })
}

/// What the millwright's ask rests on: a person's approval of the text as it
/// is. None when it holds.
fn approval_holds(c: &Settings, a: &Ask) -> Result<Option<String>, String> {
    let record = match &a.approval {
        Err(()) => return Err("its approvals on the state store could not be read".into()),
        Ok(r) => r,
    };
    let none = || Some("no person approved a cycle of it".to_string());
    let Some(record) = record else {
        return Ok(none());
    };
    if Approval::of(record).by_comment() {
        let why = "the approval its cycle rests on is a comment, which lets nothing new begin";
        return Ok(Some(why.to_string()));
    }
    let Some(base) = record_base(record).filter(|b| base_stands(c, b)) else {
        return Ok(none());
    };
    let by = base["by"].as_str().unwrap_or("");
    let since = base["at"].as_str().unwrap_or("");
    let approver = base_approver(&base);
    let record = EditRecord::parse(&a.edit);
    let want = base["body_sha256"].as_str().unwrap_or("");
    let Some(same) = crate::text::is_approved(&record, want) else {
        return Err("its text could not be read".into());
    };
    if !same {
        return Ok(Some(format!("its text is not the text {by} approved")));
    }
    if edit_holds(&a.edit, since, approver, &|w| c.allowed(w)).is_some() {
        if edit_history_unread(&a.edit, &|w| c.allowed(w)) {
            return Err("its edit history could not be read".into());
        }
        if edit_history_unjudged_of(&record, &|w| c.allowed(w)) {
            return Err(format!(
                "its text was changed by 'unknown' since {by} approved it; a person takes the label off and asks for the finish"
            ));
        }
        return Ok(Some(format!(
            "its title or text was changed since {by} approved it"
        )));
    }
    if let Events::Read(ev) = &a.events {
        if first_unallowed_rename(ev, since, approver, &|w| c.allowed(w)).is_some() {
            return Ok(Some(format!(
                "its title or text was changed since {by} approved it"
            )));
        }
    }
    Ok(None)
}

/// What the step does with one ask.
pub fn judge(c: &Settings, credits: &Credits, a: &Ask) -> Verdict {
    let n = a.n;
    let ev: &[Event] = match &a.events {
        Events::Read(v) => v,
        _ => {
            return Verdict::Wait(log_line::wait(
                n,
                format!("{LABEL} waits: its label events could not be read"),
            ))
        }
    };
    let (who, at, how) = match asker(credits, n, ev) {
        Ok(a) => a,
        Err(line) => return Verdict::Ignore(line),
    };
    let refuse = |why: String| Verdict::Refuse {
        by: who.clone(),
        why,
    };
    if a.running {
        return refuse("a cycle of it is running: ask again once it has stopped".into());
    }
    let reason = match reason_of(a, &who, &at) {
        Ok(r) => r,
        Err(why) if why.is_empty() => {
            return Verdict::Wait(log_line::wait(
                n,
                format!("{LABEL} waits: its comments could not be read"),
            ))
        }
        Err(why) if why == NO_EDITOR || why == NO_ID => {
            return Verdict::Wait(log_line::wait(n, format!("{LABEL} waits: {why}")))
        }
        Err(why) => return refuse(why),
    };
    if how == "millwright" {
        match approval_holds(c, a) {
            Err(why) => return Verdict::Wait(log_line::wait(n, format!("{LABEL} waits: {why}"))),
            Ok(Some(why)) => return refuse(format!("the millwright may not ask it: {why}")),
            Ok(None) => {}
        }
    }
    Verdict::Finish {
        by: who,
        how,
        reason,
        at,
    }
}

/// What the step needs of the host: the label off, the finish run, the issue
/// told and the poll's log.
pub trait Hands {
    /// Whether the approval `root` that the cycle rests on still stands, asked
    /// last, of the millwright's ask alone.
    fn stands(&mut self, n: u64, root: &Base) -> Result<(), Halt>;
    /// Whether the finish runs. The hands of a dry poll say `would` in its place
    /// and answer no.
    fn goes(&mut self, would: String) -> bool;
    /// `tehas:finish` off the issue; false when it did not come off.
    fn unlabel(&mut self, n: u64) -> bool;
    /// Record the person's ask as `ticket.acted`, keyed on the moment their
    /// label event says. Called once, of an ask the step took, before the
    /// finish runs.
    fn acted(&mut self, n: u64, by: &str, at: &str);
    /// The draft's URL, or the one line of why not.
    fn finish(&mut self, n: u64, reason: &str) -> Result<String, String>;
    fn say(&mut self, n: u64, reply: Reply);
    fn log(&mut self, line: String);
    /// The ask waits or was refused for an account that does not count: the
    /// poll's report has it too, where `tehas status` shows it.
    fn held(&mut self, held: Held);
}

/// A reply of the finish: its text, and its marker typed beside it, never
/// in the text (Decided 74).
#[derive(Debug, Clone, PartialEq)]
pub struct Reply {
    pub text: String,
    pub markers: Vec<Marker>,
}

impl Reply {
    /// `text` with the finish's marker of issue `n`: what came of it, and
    /// whether the poll finished it with no one's ask.
    pub fn new(n: u64, result: FinishResult, by_poll: bool, text: String) -> Reply {
        let markers = BlueprintNo::new(n)
            .map(|no| {
                let mut m = FinishMarker::new(no, result);
                m.by_poll = by_poll;
                Marker::Finish(m)
            })
            .into_iter()
            .collect();
        Reply { text, markers }
    }
}

/// Where the manual gives the ask's marked comment. A reply points there and
/// does not quote the marker, which a 1.x reader would read as live even in
/// code (Decided 83, until T2).
pub const ASK_FORM: &str = "the tehas manual gives its first line under Finishing a stopped cycle, `/operating#finishing-a-stopped-cycle` on the factory's docs server";

/// A text as one short line, masked before it is cut.
fn one_line(t: &str) -> String {
    let flat: String = tehas_core::question::masked(t, LINE_MAX)
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let flat = flat.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out: String = flat.chars().take(LINE_MAX).collect();
    if flat.chars().count() > LINE_MAX {
        out.push_str("...");
    }
    out
}

/// The reply of a finish that opened its pull request.
pub fn opened(n: u64, by: &str, url: &str) -> Reply {
    let text = format!(
        "Tehas took `{LABEL}` off this issue and opened a draft pull request from what its stopped cycle left, as {} asked: {}\n\nNothing in the draft is vouched for by the cycle's gate: the finish rebased its branch onto the default branch and ran no gate after that. The checks and the review decide on it as on any other pull request.",
        disarm(by),
        disarm(url)
    );
    Reply::new(n, FinishResult::Opened, false, text)
}

/// The reply of a finish refused.
pub fn refused(n: u64, why: &str) -> Reply {
    let text = format!(
        "Tehas took `{LABEL}` off this issue and finished nothing: {}. To ask again, write a new comment that starts with the millwright's finish marker for this issue, the reason after it, and apply `{LABEL}`: {ASK_FORM}.",
        disarm(why)
    );
    Reply::new(n, FinishResult::Refused, false, text)
}

/// The step over the asks, in order.
pub fn step(c: &Settings, credits: &Credits, asks: &[Ask], hands: &mut dyn Hands) {
    for a in asks {
        let n = a.n;
        let mut doubts = uncounted(a);
        let verdict = judge(c, credits, a);
        if matches!(verdict, Verdict::Refuse { .. }) {
            doubts.extend(uncounted_change(c, a));
        }
        // An ask that ends for another reason waits for none of them.
        let told = match verdict {
            Verdict::Refuse { .. } => !a.running,
            Verdict::Wait(_) => true,
            Verdict::Ignore(_) | Verdict::Finish { .. } => false,
        };
        for held in doubts {
            hands.log(crate::decide::uncounted_line(&held));
            if told {
                hands.held(held);
            }
        }
        match verdict {
            Verdict::Ignore(line) | Verdict::Wait(line) => hands.log(line),
            Verdict::Refuse { by, why } => {
                if hands.unlabel(n) {
                    hands.log(format!(
                        "finish #{n}: refused, asked by {by}: {}",
                        one_line(&why)
                    ));
                    hands.say(n, refused(n, &why));
                }
            }
            Verdict::Finish {
                by,
                how,
                reason,
                at,
            } => {
                // No person asks: a removal or a hold since ends the approval.
                let root = a.approval.as_ref().ok().and_then(Option::as_ref);
                let root = root.and_then(|r| Approval::of(r).base());
                let stands = match (how, root) {
                    ("millwright", Some(root)) => hands.stands(n, &root),
                    _ => Ok(()),
                };
                if let Err(Halt::Unread(why)) = stands {
                    hands.log(log_line::wait(n, format!("{LABEL} waits: {why}; an allowed account's own {LABEL} runs it without that"
                    )));
                    continue;
                }
                let would = format!(
                    "would take {LABEL} off #{n}, finish it, which may open its pull request, and say there how that ended, asked by {by} ({how}): {}",
                    one_line(&reason)
                );
                if stands.is_ok() && !hands.goes(would) {
                    continue;
                }
                if !hands.unlabel(n) {
                    continue;
                }
                if let Err(Halt::Ended(why)) = stands {
                    let why = format!("the millwright may not ask it: {why}");
                    hands.log(format!("finish #{n}: refused, asked by {by}: {why}"));
                    hands.say(n, refused(n, &why));
                    continue;
                }
                // The person's ask is a recorded act of theirs, once, of
                // the moment their label event says. The millwright's own
                // ask is the factory acting, not a person, and raises
                // nothing (T11.9).
                if how == "label" {
                    hands.acted(n, &by, &at);
                }
                match hands.finish(n, &reason) {
                    Ok(url) => {
                        hands.log(format!(
                            "finish #{n}: opened {url}, asked by {by} ({how}): {}",
                            one_line(&reason)
                        ));
                        hands.say(n, opened(n, &by, &url));
                    }
                    Err(why) => {
                        hands.log(format!(
                            "finish #{n}: refused, asked by {by} ({how}): {}",
                            one_line(&why)
                        ));
                        hands.say(n, refused(n, &why));
                    }
                }
            }
        }
    }
}

/// What is told of the command that refused, from the line `tehas-cycle finish`
/// prints before its refusal, as a line for the poll's log. The issue is told
/// only the refusal.
pub fn said(n: u64, ran: &Ran) -> Option<String> {
    let lead = format!("tehas-cycle: finish: #{n}: the command said: ");
    ran.err
        .lines()
        .find_map(|l| l.trim().strip_prefix(lead.as_str()))
        .filter(|w| !w.trim().is_empty())
        .map(|w| {
            format!(
                "the finish of #{n} was refused, the command said: {}",
                one_line(w)
            )
        })
}

/// What `tehas-cycle finish` answered: the URL it printed, or its line of why
/// not, without the command's own prefix. A last line without that prefix is
/// another program's and is never quoted.
pub fn outcome(n: u64, ran: &Ran, bound: u64) -> Result<String, String> {
    let last = |t: &str| {
        t.lines()
            .map(str::trim)
            .rfind(|l| !l.is_empty())
            .unwrap_or("")
            .to_string()
    };
    match ran.status {
        Some(0) => {
            let url = last(&ran.out);
            if url.starts_with("https://") && !url.contains(char::is_whitespace) {
                Ok(url)
            } else {
                Err("tehas-cycle finish printed no pull request".into())
            }
        }
        Some(1) => {
            let line = last(&ran.err);
            let prefix = format!("tehas-cycle: finish: #{n}: ");
            match line.strip_prefix(&prefix) {
                Some(why) if !why.is_empty() => Err(why.to_string()),
                _ if !line.is_empty() => {
                    Err("tehas-cycle finish ended without a reason of its own".into())
                }
                _ => Err("tehas-cycle finish refused and said nothing".into()),
            }
        }
        Some(rc) => Err(format!("tehas-cycle finish could not run (exit {rc})")),
        // A program that could not be started says so in `err`, with no
        // output; one the bound ended said nothing of its own.
        None if ran.err.ends_with("could not be run") => {
            Err("tehas-cycle finish could not be run".into())
        }
        None => Err(format!(
            "tehas-cycle finish did not end within {bound} seconds"
        )),
    }
}

#[cfg(test)]
mod tests;
