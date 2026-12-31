//! snapshot(): what one poll would read, in the JSON shape Snapshot::parse
//! takes. GitHub in one paged query and the per-issue reads the rules make of
//! the issues they decide about, the store's read verbs, and this host's files
//! and locks. Nothing is written.

use super::run::{Calls, ReadFail};
use super::who::Who;
use super::{board, comments, credit, host, models, queue_shapes, store};
use crate::apply::{said_file, SAID_MAX};
use crate::decide::has;
use crate::settings::Settings;
use crate::snapshot::FailedRead;
use crate::text;
use crate::text::closing_numbers;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU64;
use std::path::Path;
use tehas_adapter_api::caller::{met_unknown, said_after, said_briefly, unknown_query};
use tehas_core::events::Events;
use tehas_core::home::{Home, State};
use tehas_core::lock::Probe;
use tehas_core::own_changes;
use tehas_core::retry::{again, again_in_time, passing};
use tehas_ports::{
    BlockerState, BlueprintNo, Board, Bound, Got, Outcome, TicketEvent, Took, Unread,
};

/// Where the snapshot reads from, and with what.
pub struct Sources<'a> {
    pub home: &'a Path,
    pub calls: Calls,
    pub systemctl: String,
    pub now: i64,
    pub models: models::Models,
    /// The subagent provider's endpoint, url and key, as the probe found it.
    pub endpoint: (String, String),
    /// The code host's read handle, from the program's wiring: None when
    /// it made none, and a read through it is then unreadable. The queue
    /// reads its open pull requests through it.
    pub code_host: Option<Box<dyn tehas_ports::CodeHost>>,
    /// The blueprints port's read handle, from the same wiring: None when
    /// it made none, and an edit history read through it is then a failed
    /// read.
    pub blueprints: Option<Box<dyn tehas_ports::Blueprints>>,
    /// The board handle, from the program's wiring: the queue read asks it
    /// for the open work, and the blockers' states are read through it.
    /// None when it made none: the poll fails closed on the queue, and no
    /// blocker's state is readable.
    pub board: Option<Box<dyn tehas_ports::Board>>,
    /// The tickets handle: the queue reads the closed issues still carrying
    /// the running mark, the repository's marks and, when asked, the
    /// owner's issue types through it.
    pub tickets: Option<Box<dyn tehas_ports::Tickets>>,
    /// A mark as the site spells its label word: the queue's mapping names
    /// the marks of the open work with it, from the program's wiring.
    pub mark_name: crate::apply::MarkName,
    /// A marker as the site writes it: the comment's mapping names its
    /// markers with it, from the program's wiring.
    pub marker_text: crate::apply::MarkerText,
    /// Lines the reads leave for the poll to say once, each once: the code
    /// host's refusal of the branch's checks (`read::checks::refused`),
    /// an ids file that cannot be read, so no answer counts, a planning
    /// session's history of marks that failed (`read::own::marks_unread`),
    /// and what the board met under the queue's open work (`board_met`).
    pub said: Vec<String>,
    /// What the snapshot read that credit takes, judged once the poll has
    /// settled the pins. None until a snapshot is read.
    pub credit: Option<credit::Inputs>,
    /// The kind of the queue read's failure, as the health record names it,
    /// set by the read that failed: the ports know the class of a failure
    /// without words, and the poll records the class rather than class the
    /// line it logs. Empty when the failed read was not the queue's.
    pub faults: Vec<&'static str>,
    /// Up to where the changed issues' titles were read (`read::titles`), for
    /// the poll to keep once it may label. None where none were read.
    pub titles_read: Option<super::titles::Place>,
}

/// The repository's current name as the code host names its project, None
/// when no handle stands or the facts cannot be read.
fn repo_name(src: &mut Sources) -> Option<String> {
    let facts = src.code_host.as_deref_mut()?.facts().ok()?;
    Some(facts.name.as_str().to_string())
}

/// The facts a decision names in needs that are read only when it asks:
/// the sandbox image's and the model's answers to images, and whether the
/// image takes --continue-pr. Returns whether any was read.
pub fn fill(src: &Sources, snap: &mut Value, needs: &[&str]) -> bool {
    let mut read = false;
    if needs.contains(&"images") && snap.get("images").is_none() {
        let (url, key) = &src.endpoint;
        snap["images"] = models::images(&src.models, url, key, &models::server());
        read = true;
    }
    if needs.contains(&"continues") && snap.get("continues").is_none() {
        snap["continues"] = json!(models::continues());
        read = true;
    }
    read
}

/// An open issue of the issue type `name` carries `label` from here on, as
/// though GitHub had given it: every rule that holds an issue on the label
/// holds it on the type too. The label itself still counts.
fn typed_as_label(open: &mut [queue_shapes::Open], name: &str, label: &str) {
    for o in open {
        if o.node.pointer("/issueType/name").and_then(Value::as_str) == Some(name)
            && !has(&o.labels, label)
        {
            o.labels.push(label.to_string());
        }
    }
}

fn listed<'a>(open: impl IntoIterator<Item = &'a queue_shapes::Open>, label: &str) -> Value {
    Value::Array(
        open.into_iter()
            .filter(|o| has(&o.labels, label))
            .map(|o| {
                json!({"number": o.number,
                    "labels": o.labels.iter().map(|l| json!({"name": l})).collect::<Vec<_>>()})
            })
            .collect(),
    )
}

/// What the queue asks of each open issue's history: every mark's events
/// whole beside the newest retitle. The reopenings are whole too: a window
/// that drops one says the history goes on, and each such issue would cost a
/// read of its own. It does not ask for the kind `Unknown`, which a move of
/// the issue would come as: an adapter that does not serve that kind refuses
/// the whole read, and no issue would start.
fn queue_history() -> Vec<(tehas_ports::HappenedKind, tehas_ports::Window)> {
    use tehas_ports::{HappenedKind, Window, ALL_MAX};
    vec![
        (HappenedKind::Marked, Window::Whole(ALL_MAX)),
        (HappenedKind::Unmarked, Window::Whole(ALL_MAX)),
        (
            HappenedKind::Retitled,
            Window::Last(std::num::NonZeroU32::MIN),
        ),
        (HappenedKind::Reopened, Window::Whole(ALL_MAX)),
    ]
}

/// The queue as the ports answer it: the open work, with the history of its
/// marks and retitles and the changes that close each issue, on
/// `Board::open_work`; the open pull requests with their bodies
/// on the code host; and the closed issues still carrying the running mark,
/// the repository's marks with their ids and, when the settings name an
/// improvement type, the owner's issue types, on the tickets port. All of
/// it mapped into the page's shapes by `read::board`. A handle the wiring
/// could not make, or a read the site refused, ends the poll as a failed gh
/// read did: the rules never decide from a queue that could not be read.
/// The numbers of the open tickets this seam cannot give as issues come
/// back beside it, each with the line of why: they hold a slot and are
/// never started.
///
/// `on_record` are the issues that need no mark for a rule to act on them: those
/// `tehas start` approved and those owed a retry.
fn queue(
    src: &mut Sources,
    c: &Settings,
    on_record: &[u64],
    paused: bool,
) -> Result<Queued, ReadFail> {
    use std::num::NonZeroU32;
    use tehas_ports::{
        BoardAsk, Bound, ChangeStates, Depth, Filter, Mark, Outcome, State, TicketKey, Window,
    };
    let faults = &mut src.faults;
    let mut fail = |what: &str, o: Outcome| {
        faults.push(match unknown_query(&o) {
            true => tehas_ports::UNKNOWN_QUERY,
            false => tehas_core::adapter_fails::line_of(&o),
        });
        ReadFail {
            line: format!(
                "ERROR: the {what} of the queue could not be read: {}",
                said_briefly(&o)
            ),
        }
    };
    // Every open issue, every closed running issue and every mark: the
    // queue takes them all, and one past the bound ends the poll as a
    // failed read would.
    let bound = Bound::new(u32::MAX).expect("u32::MAX is a bound");
    // The ask the queue makes of the board: no notes, the history the rules
    // read, and the open changes that close each issue.
    let mut ask = BoardAsk::new(Depth::Cut { notes: 0 });
    ask.history_by_kind = queue_history();
    ask.changes = Some((
        ChangeStates::Open,
        Window::Last(NonZeroU32::new(20).expect("20 is a window")),
    ));
    // The running mark is the bot's own: every running cycle carries it,
    // the bot applies it alone, and the rules read the mark and the lock
    // rather than its events. The page answers it without, and the board
    // reads nothing apart for it.
    ask.marks_not_read = vec![tehas_ports::Mark::State(tehas_ports::State::Running)];
    ask.filter.carrying_any = queue_marks();
    let doubts = host::finish_doubts(src.home).into_iter().map(|h| h.issue);
    let refreshes = host::requests(src.home).0.into_iter().map(|(n, _)| n);
    // A paused poll labels nothing, so it leaves the titles to a later one.
    let mut titled = Vec::new();
    if let Some(tickets) = src.tickets.as_deref_mut().filter(|_| !paused) {
        match super::titles::changed(tickets, src.home) {
            Ok((found, next)) => (titled, src.titles_read) = (found, Some(next)),
            Err(o) => src.said.push(format!(
                "the issues that changed could not be read, so none gets the label {} from its title this poll: {}",
                text::EPIC,
                said_briefly(&o)
            )),
        }
    }
    let also: Vec<u64> = (doubts.chain(refreshes))
        .chain(on_record.iter().copied())
        .chain(titled)
        .collect();
    let (work, met) = {
        let board = src.board.as_mut().ok_or_else(|| ReadFail {
            line: "ERROR: the poll has no board handle to read the queue by".to_string(),
        })?;
        let mut read = again_in_time(|| board.open_work(&ask, bound));
        // An industry of an older release does not know the question by label.
        // Every open issue is asked for then, as before there was one; the poll
        // says at its end what to update.
        if read.as_ref().is_err_and(unknown_query) {
            ask.filter.carrying_any.clear();
            read = again_in_time(|| board.open_work(&ask, bound));
        }
        let work = read.map_err(|o| {
            let more = unread_queue(&o, tehas_adapter_api::caller::too_long());
            let failed = fail("open work", o);
            ReadFail {
                line: failed.line + &more,
            }
        })?;
        let work = with_named(board.as_mut(), work, &ask, &also);
        let met = met_unknown();
        let work = from_labels(board.as_mut(), work, ask.changes, &mut src.said);
        board_met(board.as_mut(), met, &mut src.said);
        (work, met)
    };
    let mark_name = src.mark_name;
    let (closed_running, labels, marks) = {
        let tickets = src.tickets.as_mut().ok_or_else(|| ReadFail {
            line: "ERROR: the poll has no tickets handle to read the queue by".to_string(),
        })?;
        // The closed issues that still carry the running mark, as the page
        // gave their numbers. A key that is no number names no issue.
        let closed_running: Vec<u64> = (again(|| {
            tickets.list(
                &Filter {
                    open: Some(false),
                    carrying: vec![Mark::State(State::Running)],
                    ..Default::default()
                },
                bound,
            )
        })
        .map_err(|o| fail("closed running issues", o))?
        .into_items())
        .into_iter()
        .filter_map(|d| match d.key {
            TicketKey::Number(n) => Some(n.get()),
            TicketKey::Key(_) => None,
        })
        .collect();
        let marks = again(|| tickets.marks(bound)).map_err(|o| fail("repository's marks", o))?;
        let labels: Vec<Value> = (marks.items().iter())
            .filter_map(|h| {
                let name = mark_name(&h.mark);
                (!name.is_empty() && name.starts_with("tehas:"))
                    .then(|| json!({"id": h.id.as_str(), "name": name}))
            })
            .collect();
        (closed_running, labels, marks)
    };
    let kinds = c
        .improvement_type
        .as_ref()
        .map(|_| {
            let tickets = src.tickets.as_mut().ok_or_else(|| ReadFail {
                line: "ERROR: the poll has no tickets handle to read the queue by".to_string(),
            })?;
            again(|| tickets.kinds())
                .map(|w| w.into_items())
                .map_err(|o| fail("the owner's issue types", o))
        })
        .transpose()?;
    let who = Who::of(src.home, c);
    let words = board::Words {
        repo: &c.repo,
        mark: &mark_name,
        who: &who,
    };
    // An answer that could not be read, or that took longer than its call
    // has, holds the starts, which are what rests on it. Any other failure is
    // the queue's.
    let (pulls, pulls_unread) = match src.code_host.as_mut() {
        None => (None, None),
        Some(h) => match own_open(h.as_mut(), c, &words, bound) {
            Ok(own) => (Some(own), None),
            Err(f) if unknown_query(&f.why) => (None, Some(said_briefly(&f.why).to_string())),
            Err(f) if matches!(f.why, Outcome::Unread(_)) => (None, Some(f.line())),
            Err(f) if timed_out(&f.why) => (None, Some("the call timed out".to_string())),
            Err(f) => return Err(fail("open pull requests", f.why)),
        },
    };
    let mut m = board::queue(&work, pulls.as_deref(), kinds.as_deref(), &words);
    // The site's word on which files of each open ticket's text it holds as
    // its own, asked while the poll holds its handles and stamped beside the
    // ticket. An answer that could not be read stamps null: the judge waits
    // on it and never takes an unread list for an empty one.
    if let Some(blues) = src.blueprints.as_mut() {
        for o in m.queue.open.iter_mut() {
            let text = o
                .node
                .get(tehas_core::events::RAW_BODY)
                .or_else(|| o.node.get("body"))
                .and_then(Value::as_str)
                .unwrap_or("");
            o.node["attachments"] = match blues.attachments_in(text) {
                Ok(list) => Value::Array(
                    list.into_iter()
                        .map(|a| Value::String(a.link.as_str().to_string()))
                        .collect(),
                ),
                Err(_) => Value::Null,
            };
        }
    }
    let unread = m
        .unread
        .iter()
        .filter_map(|(k, o)| match k {
            TicketKey::Number(n) => Some((n.get(), said_after(o, met).to_string())),
            TicketKey::Key(_) => None,
        })
        .collect();
    m.queue.closed_running = closed_running;
    // The marks were read: the list is the answer, the empty one included.
    // A read that was never made is absent elsewhere, never a short list
    // here: the page that made the read always named `tehasLabels`, and the
    // pins of state/labels keep the difference the two make.
    m.queue.labels = Some(Value::Array(labels));
    Ok(Queued {
        queue: m.queue,
        unread,
        work,
        marks: Ok(marks),
        pulls_unread,
    })
}

/// Whether the time of the call was over before its answer came.
fn timed_out(o: &Outcome) -> bool {
    use tehas_ports::Passing::Timeout;
    matches!(o, Outcome::Unavailable { why: Timeout, .. })
}

/// The open pull requests that may hold an issue, by the rule of `own_pull`,
/// each with its body.
fn own_open(
    h: &mut dyn tehas_ports::CodeHost,
    c: &Settings,
    words: &board::Words,
    bound: Bound,
) -> Result<Vec<tehas_ports::ChangeDigest>, own_changes::Failed> {
    own_changes::in_parts(
        &tehas_ports::ChangeFilter::default(),
        bound,
        |d| {
            let head = board::head_repo(d, words).unwrap_or("");
            let author = d.author.as_ref().map_or("", |a| a.login.as_str());
            !head.is_empty()
                && head.eq_ignore_ascii_case(&c.repo)
                && tehas_core::accounts::own_author(author, &c.bot_login, |a| c.allowed(a))
        },
        |filter, bound| again_in_time(|| h.changes(filter, bound)),
    )
}

/// The marks that put an issue in the queue: every one of ours but the epic
/// mark, which asks for nothing. An issue without any is none of a poll's
/// business, and a project can have thousands (#6108).
fn queue_marks() -> Vec<tehas_ports::Mark> {
    use tehas_ports::Mark;
    let mut marks = Mark::closed();
    marks.retain(|m| *m != Mark::Epic);
    marks
}

/// The open work with the open issues beside it that the rules read for one of
/// the queue and that need carry no mark themselves: the parent of each, whose
/// approval its parts may start on, and `also`, which the host's own records
/// name. They are read by number, all in
/// one call, so what they cost follows the queue and not the project. A closed
/// or missing one stays out, as the list of the open ones would leave it; one
/// that could not be read stands as unread.
fn with_named(
    board: &mut dyn Board,
    mut work: tehas_ports::OpenWork,
    ask: &tehas_ports::BoardAsk,
    also: &[u64],
) -> tehas_ports::OpenWork {
    use tehas_ports::{Filter, Ref, TicketKey, Whole};
    let number = |key: &TicketKey| match key {
        TicketKey::Number(n) => Some(*n),
        TicketKey::Key(_) => None,
    };
    let items = work.items.items();
    let listed: BTreeSet<NonZeroU64> = items.iter().filter_map(|(k, _)| number(k)).collect();
    let parents =
        items.iter().filter_map(
            |(_, item)| match &item.as_ref().ok()?.ticket.digest.parent {
                Some(Ref::Here(key)) => number(key),
                _ => None,
            },
        );
    let also = also.iter().filter_map(|n| NonZeroU64::new(*n));
    let named: BTreeSet<NonZeroU64> = parents
        .chain(also)
        .filter(|n| !listed.contains(n))
        .collect();
    if named.is_empty() {
        return work;
    }
    let mut ask = ask.clone();
    ask.filter = Filter::default();
    let keys: Vec<TicketKey> = named.into_iter().map(TicketKey::Number).collect();
    let read = board.work_items(&keys, &ask);
    let mut items = std::mem::take(&mut work.items).into_items();
    items.extend(read.into_iter().filter(|(_, item)| match item {
        Ok(item) => item.ticket.digest.state == tehas_ports::TicketState::Open,
        Err(o) => *o != Outcome::NotFound,
    }));
    work.items = Whole::new(items);
    work
}

/// The cut issues a poll reads again from their labels, past which the
/// rest stay unread.
const LABEL_READS_MAX: usize = credit::OWN_READS_MAX;

/// The open work, each issue the board cut read again from its labels: the
/// board cuts an issue whose history of marks or whose changes are past what
/// it reads whole, and the second read asks no history at all. That history
/// stands as cut, so the credit reads the issue's own history: where that is
/// cut too, nothing is credited on it and no work starts on it. What ends a
/// cycle or a planning session reads the issue as any other. Up to
/// [`LABEL_READS_MAX`] a poll; past it, or where the second read fails too,
/// the issue stays the board's cut item and is unread (#5657).
pub(super) fn from_labels(
    board: &mut dyn Board,
    mut work: tehas_ports::OpenWork,
    changes: Option<(tehas_ports::ChangeStates, tehas_ports::Window)>,
    said: &mut Vec<String>,
) -> tehas_ports::OpenWork {
    use tehas_ports::{BoardAsk, Depth, TicketKey, Whole};
    let mut ask = BoardAsk::new(Depth::Cut { notes: 0 });
    ask.changes = changes;
    let mut read = 0;
    let mut items = Vec::new();
    for (key, item) in std::mem::take(&mut work.items).into_items() {
        let cut = matches!(item, Err(Outcome::Unread(Unread::Cut)));
        let TicketKey::Number(n) = key else {
            items.push((key, item));
            continue;
        };
        if !cut || read == LABEL_READS_MAX {
            items.push((key, item));
            continue;
        }
        read += 1;
        match board.work_item(&key, &ask) {
            Ok(mut labels) => {
                let mut history = Took::default();
                history.more = true;
                labels.ticket.history = history;
                said.push(format!(
                    "the board could not read #{n} whole: it is read from its labels, and none of them is credited unless its own history reads whole"
                ));
                items.push((key, Ok(labels)));
            }
            Err(_) => items.push((key, item)),
        }
    }
    work.items = Whole::new(items);
    work
}

/// What the board's handle met under an open work it answered, for the poll
/// to say: each kind once, and a take that failed as that.
fn board_met(board: &mut dyn Board, met: bool, said: &mut Vec<String>) {
    let lines = match board.take_reports() {
        Ok(reports) => reports
            .iter()
            .map(|r| {
                format!(
                    "the read of the open work met a failure: {}",
                    said_after(&r.outcome, met)
                )
            })
            .collect(),
        Err(o) => vec![format!(
            "the read of the open work gave no word on the failures it met: {}",
            o.line()
        )],
    };
    for l in lines {
        if !said.contains(&l) {
            said.push(l);
        }
    }
}

/// What a person can do about an open work that is too much for one read, as
/// the end of the poll's line: longer than its call takes, with `long` where
/// the host said how long it was, or not whole within its call's time, which
/// a slow site brings about too.
/// Nothing of any other failure.
fn unread_queue(o: &Outcome, long: Option<tehas_adapter_api::caller::TooLong>) -> String {
    use tehas_ports::{Passing, Unread};
    let act = "close the ones that are done with";
    match o {
        Outcome::Unread(Unread::Cut) => {
            let long = long.map_or(String::new(), |l| {
                let mib = |n: u64| n.div_ceil(1 << 20);
                format!(" ({} MiB, the bound is {} MiB)", mib(l.bytes), mib(l.most))
            });
            format!("{long}: the open issues with a label of tehas are too much for one read, {act}")
        }
        Outcome::Unavailable {
            why: Passing::Timeout,
            ..
        } => format!("; where this comes at every poll, the site is slow, or the open issues with a label of tehas are too many for the time of one read: {act}"),
        _ => String::new(),
    }
}

/// The queue in the page's shapes, the tickets that could not be given as
/// issues, and the ports' answers the credit reads again.
struct Queued {
    queue: queue_shapes::Queue,
    unread: Vec<(u64, String)>,
    work: tehas_ports::OpenWork,
    marks: tehas_ports::Got<tehas_ports::Whole<tehas_ports::MarkHeld>>,
    /// Why the open pull requests could not be read, None when they were or
    /// no handle asked.
    pulls_unread: Option<String>,
}

/// The page's events for the whole history it read for the judge: Some of
/// the events a read that answered whole took, and none for a read that
/// failed or came back holding more than it took. The judge reads a `more`
/// history as cut and lets the issue wait, and the page says so rather
/// than show a cut history as whole; the page's own caller shapes the
/// answer the REST list would have given.
fn page_events(got: &Option<tehas_ports::Got<Took<TicketEvent>>>) -> Option<&[TicketEvent]> {
    match got {
        Some(Ok(took)) if !took.more => Some(&took.items),
        _ => None,
    }
}

/// Whether a whole history read says the history is past what it holds:
/// cut, or answered with more than it took. A read that failed otherwise
/// may answer the next poll, and holds the issue as before.
fn past_the_read(got: &tehas_ports::Got<Took<TicketEvent>>) -> bool {
    match got {
        Ok(took) => took.more,
        Err(o) => *o == Outcome::Unread(Unread::Cut),
    }
}

/// The snapshot, or the line the poll logs when a read it cannot do
/// without failed.
pub fn snapshot(src: &mut Sources, c: &Settings) -> Result<Value, ReadFail> {
    let home = src.home;
    let who = Who::of(home, c);
    let mut s = json!({"now": src.now, "hostname": host::hostname()});
    s["pause_flag"] = host::pause(home);
    s["limit"] = host::limit(home, src.now);
    s["last_why"] = json!(host::last_why(home));
    // As $(head -c 1000) leaves it: no final newlines.
    s["branch_note"] = json!(host::head(&Home::new(home).state(State::BranchCheck), 1000)
        .trim_end_matches('\n')
        .to_string());
    s["refresh_held"] = json!(host::head(
        &Home::new(home).state(State::RefreshHeld),
        crate::snapshot::HELD_MAX
    ));
    s["push_fault"] = host::push_fault(home);
    if c.read_only {
        // Records that cannot be read are not none: the poll would start the
        // same issue again, so it ends here, as a failed queue read does.
        let ran = tehas_core::read_only::recorded_checked(home).map_err(|e| ReadFail {
            line: format!(
                "ERROR: {} cannot be read: {e}. The poll does nothing until it can",
                State::ReadOnly.relative()
            ),
        })?;
        s["read_only_ran"] = json!(ran);
    }
    s["refine_told"] = json!(host::refine_told(home));
    let ended_at = tehas_core::approval::comments_ended(home);
    s["comments_ended_unread"] = json!(ended_at.is_err());
    s["comments_ended"] = json!(ended_at.unwrap_or_default());
    s["approval_said"] = json!(host::approval_said(home));

    s["order"] = store::order(&mut src.calls);
    // A paused poll starts none of them, so it asks for none.
    let hosts = (!paused(&s)).then(|| store::hosts(&mut src.calls));
    // The parks owed a retry. One whose issue lost its labels is spent, which
    // takes the issue's own read.
    let owed = (!paused(&s)).then(|| store::owed(&mut src.calls));
    let on_record: Vec<u64> = ([&hosts, &owed].into_iter().flatten())
        .filter_map(Value::as_array)
        .flatten()
        .filter_map(|h| h.get("issue").and_then(Value::as_u64))
        .collect();
    let Queued {
        queue: mut q,
        unread,
        work,
        marks,
        pulls_unread,
    } = queue(src, c, &on_record, paused(&s))?;
    if let Some(why) = &pulls_unread {
        s["pulls_unread"] = json!(why);
    }
    // The board answers by a repository's id, which a rename leaves
    // standing, so the poll reads the repository's name and checks it
    // against the setting.
    s["repo"] = json!(repo_name(src));
    let calls = &mut src.calls;
    if let Some(labels) = q.labels.take() {
        s["tehas_labels"] = labels;
    }
    // Which issues the page cut short is read of the labels as GitHub gave
    // them, before an issue of the improvement type is given the label below.
    let dropped_of_page: Vec<u64> = q
        .open
        .iter()
        .filter(|o| queue_shapes::dropped_events(o, &[queue_shapes::RUNNING]))
        .map(|o| o.number)
        .collect();
    if let Some(t) = &c.improvement_type {
        s["issue_types"] = json!(q.issue_types);
        typed_as_label(&mut q.open, t, crate::decide::IMPROVEMENT);
    }
    s["user"] = json!({"login": c.bot_login});
    // A file that is not there gives no id: the bot is then known by its
    // login, as before the first record. One that cannot be read counts no
    // answer this poll: the questions and the parks that may lift are read
    // as failed below, so no comment is taken for the bot's by its login.
    let ids = tehas_core::accounts::read_checked(home);
    s["bot_id"] = json!(ids.as_ref().ok().and_then(|m| tehas_core::accounts::id_of(
        m,
        &tehas_core::accounts::bot_key(&c.bot_login)
    )));
    let ids_unread = ids.err().map(|u| ReadFail {
        line: format!(
            "the bot's user id cannot be read, so no answer counts: {}",
            u.says(tehas_core::accounts::FILE)
                .trim_start_matches("tehas: ")
        ),
    });
    if let Some(f) = &ids_unread {
        src.said.push(f.line.clone());
    }
    // What rule 6 holds an issue on out of an open pull request's body:
    // every open pull request of `own_pull` that names it with a closing
    // keyword, by number, whatever base it targets. GitHub's own links are
    // kept to the same pull requests.
    names_from_bodies(&mut s, &q, c, src.code_host.as_deref());
    let mut issues = Map::new();
    for o in &q.open {
        let mut i = queue_shapes::issue(o);
        if let Some(prs) = i.get_mut("prs").and_then(Value::as_array_mut) {
            prs.retain(|p| own_pull(p, c));
        }
        issues.insert(o.number.to_string(), Value::Object(i));
    }
    // Those the page left out have their whole history read of the port,
    // once each: the answer serves the page and the credit judge alike.
    // The bot's `RUNNING` mark is the one label the queue does not ask about:
    // every running cycle carries it, the bot applies it alone, and the rules
    // read the mark and the lock file rather than its events.
    // The open issues the poll labels `epic`. Whether a person took the
    // label off is read of their events: a page whose timeline holds no
    // event of the label may have cut a removal off, so it is read whole.
    let epic_titled: Vec<&queue_shapes::Open> = q
        .open
        .iter()
        .filter(|o| queue_shapes::epic_titled(o))
        .collect();
    s["epic_titled"] = epic_titled.iter().map(|o| json!(o.number)).collect();
    let dropped: Vec<u64> = q
        .open
        .iter()
        .filter(|o| {
            dropped_of_page.contains(&o.number)
                || (epic_titled.iter().any(|e| e.number == o.number)
                    && !queue_shapes::has_event_of(o, text::EPIC))
        })
        .map(|o| o.number)
        .collect();
    // The dropped issues' events are the whole histories the credit judge
    // reads of them: one read of the port answers both, bounded by the
    // port's own cap. The page keeps the shape the REST read gave, and a
    // history that could not be read is the same failed answer.
    let mut answers: BTreeMap<u64, Got<Took<TicketEvent>>> = BTreeMap::new();
    for &n in &dropped {
        let got = NonZeroU64::new(n).and_then(|no| {
            src.tickets
                .as_deref_mut()
                .map(|t| credit::whole_history(t, no))
        });
        issues[&n.to_string()]["events"] = match page_events(&got) {
            Some(items) => queue_shapes::events(&json!({queue_shapes::TIMELINE: {"nodes":
                board::event_nodes(items, &who, &src.mark_name)}})),
            None => json!({"failed": true}),
        };
        if let Some(got) = got {
            answers.insert(n, got);
        }
    }
    // An issue whose history is past what the read holds whole credits no
    // label, so no rule may start it: it is no candidate of one, and the
    // rules that read its events never hold it unread for that. Its
    // question, its finish and the end of its cycle read it as any other
    // (#5657).
    let past: BTreeSet<u64> = answers
        .iter()
        .filter(|(_, got)| past_the_read(got))
        .map(|(n, _)| *n)
        .collect();
    let startable: Vec<&queue_shapes::Open> = q
        .open
        .iter()
        .filter(|o| !past.contains(&o.number))
        .collect();
    src.credit = Some(credit::Inputs {
        work,
        cut: dropped.iter().copied().collect(),
        answers,
        marks_before: marks,
    });
    for (key, label) in [
        ("ready", "tehas:ready"),
        ("blocked", "tehas:blocked"),
        ("plans", "tehas:plan"),
    ] {
        s[key] = listed(startable.iter().copied(), label);
    }
    s["refines"] = listed(&q.open, crate::decide::refine_gone::REFINE);
    s["asking"] = listed(&q.open, "tehas:question");
    // The ones still open that nobody asked for again and nothing runs.
    let waits = |n: u64| {
        let o = q.open.iter().find(|o| o.number == n);
        o.is_some_and(|o| {
            !has(&o.labels, crate::finish::LABEL) && !has(&o.labels, queue_shapes::RUNNING)
        })
    };
    let doubts = host::finish_doubts(home);
    s["finish_doubts"] = (doubts.iter().filter(|h| waits(h.issue)))
        .map(|h| json!(h))
        .collect();
    s["awaiting"] = Value::Array(
        q.open
            .iter()
            .filter(|o| has(&o.labels, "tehas:awaiting-merge"))
            .map(|o| json!({"number": o.number}))
            .collect(),
    );
    let mut marked: Vec<Value> = q
        .open
        .iter()
        .filter(|o| has(&o.labels, queue_shapes::RUNNING))
        .map(|o| json!({"number": o.number, "state": "OPEN"}))
        .collect();
    marked.extend(
        q.closed_running
            .iter()
            .map(|n| json!({"number": n, "state": "CLOSED"})),
    );
    s["marked"] = Value::Array(marked);
    s["planning"] = q
        .open
        .iter()
        .filter(|o| has(&o.labels, "tehas:planning"))
        .map(|o| json!(o.number))
        .collect();

    // The store and the locks.
    let sessions = store::sessions(calls);
    if let Some(list) = sessions.as_array() {
        let list: Vec<Value> = list
            .iter()
            .map(|x| {
                let mut x = x.clone();
                if x.get("running") == Some(&json!(true)) {
                    let n = x["issue"].as_u64().unwrap_or(0);
                    let (flight, rc) = host::turn(home, n, &src.systemctl);
                    x["in_flight"] = json!(flight);
                    x["rc"] = json!(rc);
                    x["refused"] = json!(host::refused(home, n));
                }
                x
            })
            .collect();
        s["plan_open"] = Value::Array(list);
    } else {
        s["plan_open"] = sessions;
    }
    // A listing that fails is no list of none: the rules end the poll on it.
    let locks = host::cycles(home).unwrap_or_else(|| {
        s["running_unlisted"] = json!(true);
        Vec::new()
    });
    let mut running: Vec<Value> = locks
        .iter()
        .map(|n| json!({"issue": n, "how": ""}))
        .collect();
    let mut refresh_rows: Vec<u64> = Vec::new();
    // The open records no process holds the lock of: cycles that died without
    // a word, which the poll ends as lost (T11.3). Asked on every poll, as a
    // lost cycle holds no lock to list. A failure with no lock held stops
    // nothing: the next poll asks again.
    let records = store::cycles(calls);
    if let Ok(r) = &records {
        let lost: Vec<Value> = r
            .iter()
            .filter(|x| x["lost"] == json!(true) && x["attempt"].as_u64().is_some_and(|a| a > 0))
            .map(|x| json!({"issue": x["issue"], "attempt": x["attempt"]}))
            .collect();
        s["lost"] = Value::Array(lost);
    }
    // The open issues marked running with no cycle on this host and no open
    // record: the cycle ended and the mark stayed. What the store holds of
    // its end is read below. Records that could not be read could hide an
    // end: every such issue is then unread, and the next poll parks it.
    let records_read = records.is_ok();
    let ended: Vec<u64> = q
        .open
        .iter()
        .filter(|o| has(&o.labels, queue_shapes::RUNNING) && !locks.contains(&o.number))
        .filter(|o| {
            records.as_ref().map_or(true, |r| {
                !r.iter().any(|x| x["issue"].as_u64() == Some(o.number))
            })
        })
        .map(|o| o.number)
        .collect();
    if !locks.is_empty() {
        // The earliest start of a running cycle: a change of one opened
        // since, so updated since then.
        let since = records.as_ref().ok().and_then(|r| {
            r.iter()
                .filter(|x| x["issue"].as_u64().is_some_and(|n| locks.contains(&n)))
                .filter_map(|x| x["took"].as_u64())
                .filter(|t| *t > 0)
                .min()
        });
        match records {
            Ok(records) => {
                // took_how holds every row the store lists, held or not.
                refresh_rows = records
                    .iter()
                    .filter(|r| r["how"] == "refresh")
                    .filter_map(|r| r["issue"].as_u64())
                    .collect();
                for r in running.iter_mut() {
                    if let Some(rec) = records.iter().find(|x| x["issue"] == r["issue"]) {
                        *r = rec.clone();
                    }
                }
            }
            Err(e) => s["cycles_failed"] = e,
        }
        s["bot_prs"] = bot_prs(src.code_host.as_deref_mut(), since);
    }
    s["running"] = Value::Array(running.clone());
    s["slice"] = host::slice(home, &locks);
    let (endpoint, url, key) = models::endpoint(&src.models, &models::server());
    s["endpoint"] = endpoint;
    src.endpoint = (url, key);
    let work_dir = std::env::var("TEHAS_WORK_DIR").unwrap_or_default();
    let user_home = std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default());
    // Where the trees of each issue are, as a comment names them.
    let works = std::path::Path::new(&work_dir).parent();
    let trees = works.and_then(|w| tehas_core::issue_folders::trees_in(w).ok());
    let short = |p: &std::path::PathBuf| match p.strip_prefix(&user_home) {
        Ok(rest) => format!("`~/{}`", rest.display()),
        Err(_) => format!("`{}`", p.display()),
    };
    let trees = trees.unwrap_or_default();
    let every = trees.iter().flat_map(|(_, all)| all);
    let aside = every.filter(|t| tehas_core::issue_folders::is_aside(t));
    s["trees_aside"] = json!(aside.count());
    // One issue may have trees of a former name of the project too: today's come first.
    let base = std::path::Path::new(&work_dir)
        .file_name()
        .and_then(|n| n.to_str());
    let is_todays = |all: &[std::path::PathBuf]| {
        let mut names = all.iter().filter_map(|t| t.file_name()?.to_str());
        names.any(|n| tehas_core::issue_folders::issue_of(n, base.unwrap_or("")).is_some())
    };
    let (todays, former): (Vec<_>, Vec<_>) = trees.into_iter().partition(|(_, all)| is_todays(all));
    let mut named: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (n, all) in todays.into_iter().chain(former) {
        let named = named.entry(n.to_string()).or_default();
        named.extend(all.iter().map(short));
    }
    let named = named.into_iter().map(|(n, all)| (n, json!(all.join(", "))));
    s["trees"] = Value::Object(named.collect());
    let stuck = tehas_core::left_containers::read(home);
    s["docker_silent"] = json!(stuck.silent);
    let stuck = stuck.left.into_iter().map(|(n, names)| {
        let why = names
            .iter()
            .map(|(name, whose)| tehas_core::left_containers::why(name, whose));
        (n.to_string(), json!(why.collect::<Vec<_>>().join("; ")))
    });
    s["container_left"] = Value::Object(stuck.collect());
    s["leftovers"] = host::leftovers(home, &work_dir, &user_home, src.now, c.keep_days);
    let left: Vec<u64> = s["leftovers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|l| l["issue"].as_u64())
        .collect();
    s["disk_kb"] = host::disk(home);

    // The per-issue reads the snapshot makes, gathered before any of them is
    // asked: the rules name the issues they ask the store about, and all of
    // those names are known here from the queue, the locks and the requests. One
    // run of `store batch` answers the whole list (#941), where the poll used to
    // start the store once per question -- 49 processes for one idle poll. The
    // list is not deduped here: `gather` sorts and dedups it before it asks.
    let mut per_issue: Vec<store::Read> = Vec::new();
    // A function rather than a closure: the list is whatever the caller has, and
    // a closure cannot name its type parameter.
    fn want<I: IntoIterator<Item = store::Read>>(per_issue: &mut Vec<store::Read>, reads: I) {
        per_issue.extend(reads);
    }

    // Refreshes: the history, the marks, the requests and what they read.
    let history = store::refreshed(calls);
    let mut from: Vec<u64> = history
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_u64).collect())
        .unwrap_or_default();
    from.extend(&refresh_rows);
    from.sort_unstable();
    from.dedup();
    want(
        &mut per_issue,
        from.iter().copied().map(store::Read::Approval),
    );
    // A refresh row with no lock counts as the bash's took_how does: in the
    // issues a refresh of this host may own.
    s["refresh_history"] = match history {
        Value::Array(_) => json!(from),
        e => e,
    };
    // The requests are read before the list: the clean-up of the marks runs
    // while a request waits, as well as after a refresh on record.
    let (requests, refresh_warn) = host::requests(home);
    if !refresh_warn.is_empty() {
        s["refresh_warn"] = json!(refresh_warn);
    }
    if !from.is_empty() || !requests.is_empty() {
        s["refreshing"] = refreshing_list(src.board.as_deref_mut(), src.mark_name);
    }
    // The events of the refreshing pull requests: the code host answers each
    // with one read of its change, as the issues that lost the mark are read
    // above (#1423).
    let refreshing = numbers(&s["refreshing"]);
    let answers = activity_all(src.code_host.as_deref_mut(), src.mark_name, &refreshing);
    for (pr, r) in refreshing.iter().zip(answers) {
        entry(&mut issues, *pr)["events"] = r;
    }
    want(
        &mut per_issue,
        requests.iter().map(|(n, _)| store::Read::Approval(*n)),
    );
    // The asking issues, the candidates of rule 6, and what each owes.
    let asking = numbers(&s["asking"]);
    want(
        &mut per_issue,
        asking
            .iter()
            .flat_map(|n| [store::Read::Question(*n), store::Read::Park(*n)]),
    );
    let mut candidates: BTreeSet<u64> = numbers(&s["ready"]).into_iter().collect();
    candidates.extend(numbers(&s["blocked"]));
    // The issues `tehas start` approved are candidates as the labelled ones
    // are, each open one with its labels. A paused poll asks nothing of them.
    if let Some(hosts) = hosts {
        s["host_starts"] = match hosts {
            Value::Array(list) => list
                .into_iter()
                .filter_map(|mut h| {
                    let n = h.get("issue").and_then(Value::as_u64)?;
                    let o = q.open.iter().find(|o| o.number == n)?;
                    if past.contains(&n) {
                        return None;
                    }
                    h["labels"] = o.labels.iter().map(|l| json!({"name": l})).collect();
                    candidates.insert(n);
                    Some(h)
                })
                .collect(),
            failed => failed,
        };
    }
    let candidates: Vec<u64> = candidates.into_iter().collect();
    for n in &candidates {
        if let Some(record) = host::plan_start(home, *n) {
            entry(&mut issues, *n)["plan_start"] = record;
        }
    }
    want(
        &mut per_issue,
        candidates
            .iter()
            .flat_map(|n| [store::Read::Park(*n), store::Read::Approval(*n)]),
    );
    // The driver of a retry is on its record, whichever rule starts it. Only an
    // issue that carries a label that chooses the driver costs a read, and one
    // that asks a question while its text holds no block for the driver.
    let read = crate::decide::driver_labels();
    let no_block = |o: &queue_shapes::Open| {
        let text = o.node.get(tehas_core::events::RAW_BODY);
        has(&o.labels, queue_shapes::QUESTION)
            && !text.and_then(Value::as_str).is_some_and(text::has_spec)
    };
    let lean: Vec<u64> = q
        .open
        .iter()
        .filter(|o| read.iter().any(|l| has(&o.labels, l)) || no_block(o))
        .map(|o| o.number)
        .collect();
    want(
        &mut per_issue,
        lean.iter().copied().map(store::Read::Approval),
    );
    if records_read {
        want(&mut per_issue, ended.iter().copied().map(store::Read::Park));
    }
    // Whether a start on a comment never got its cycle: asked where the
    // record of `State::CommentsEnded` holds a time.
    let unclaimed: Vec<u64> = match s["comments_ended"].is_i64() {
        true => ended.clone(),
        false => Vec::new(),
    };
    want(
        &mut per_issue,
        unclaimed.iter().copied().map(store::Read::Approval),
    );
    // One run of the store answers all of them, and the answers are read below
    // as the single calls were read. A poll that ends at the pause below pays
    // this batch for the refresh reads above the pause and nothing else: the
    // rules after it are not read at all.
    let mut asked = store::Asked::empty();
    store::gather(calls, &mut asked, &per_issue);

    for n in ended {
        let end = if records_read {
            store::last_end(calls, n)
        } else {
            Err(())
        };
        entry(&mut issues, n)["ended"] = match end {
            Ok(line) => json!({
                "line": line,
                "park": store::park(&asked, n),
                "comments": host::gives_comments(home, n),
            }),
            Err(()) => json!({"failed": true}),
        };
    }
    for n in unclaimed {
        entry(&mut issues, n)["unclaimed_comment"] = json!(store::unclaimed_comment(&asked, n));
    }
    for n in &from {
        let (_, current) = store::approval(&asked, *n);
        entry(&mut issues, *n)["current"] = current;
    }
    for n in lean {
        entry(&mut issues, n)["approval"] = store::approval(&asked, n).0;
    }
    s["refresh_requests"] = json!(requests.iter().map(|(n, _)| n).collect::<Vec<_>>());
    for (n, req) in &requests {
        let i = entry(&mut issues, *n);
        i["request"] = req.clone();
        i["refresh_said"] = json!(host::head(&said_file(home, *n), SAID_MAX));
        let (shaped, _) = store::approval(&asked, *n);
        let i = entry(&mut issues, *n);
        i["approval"] = shaped;
        i["history"] = store::history(calls, *n);
        if let Some(pr) = req.get("pr").and_then(Value::as_u64) {
            let words = board::Words {
                repo: &c.repo,
                mark: &src.mark_name,
                who: &who,
            };
            // The closing information comes from the board's answer the
            // queue read already holds, kept beside the credit reads.
            let work = src
                .credit
                .as_ref()
                .map(|i| &i.work)
                .expect("the queue read gave its work");
            let p = pull_from_host(src.code_host.as_deref_mut(), work, &words, pr);
            s["pulls"][pr.to_string()] = p;
        }
    }

    // A paused poll ends after its clean-up: what only the rules after the
    // pause read is not read.
    if paused(&s) {
        s["issues"] = Value::Object(issues);
        return Ok(s);
    }

    // The questions waiting for an answer, the blocked candidates and the
    // candidates whose park may lift read their comments in one read of the
    // whole list rather than of one issue at a time: one aliased query a chunk
    // answers every asking issue, every blocked candidate the question read does
    // not cover (#1198), and every park that may lift (#1773), and one call
    // reads the states of the blockers the whole queue names (#1161).
    let blocked = blocked_list(&q, &candidates, &asking);
    // The list is built from the park answers the batch above already holds, so
    // it is planned after that run and before this one.
    let lifting = lifting_parks(&asked, &q, &candidates, &asking);
    let wanted: Vec<u64> = asking
        .iter()
        .chain(&blocked)
        .chain(&lifting)
        .copied()
        .collect();
    // The comments come through the tickets port: each issue's notes, the
    // blueprint's comments where the item answers none, mapped by
    // `read::comments`.
    let words = comments::Words {
        marker: &src.marker_text,
        who: &who,
    };
    let mut read = comments::all(
        src.tickets.as_deref_mut(),
        src.blueprints.as_deref_mut(),
        &words,
        &wanted,
    )
    .into_iter()
    .map(|a| (*a).clone());
    let mut asked_of: BTreeMap<u64, Value> = BTreeMap::new();
    for (n, comments) in asking.iter().zip(read.by_ref()) {
        let question = store::question(&asked, *n);
        let i = entry(&mut issues, *n);
        i["question"] = question;
        i["comments"] = comments.clone();
        asked_of.insert(*n, comments);
    }
    let comments: BTreeMap<u64, Value> = blocked.into_iter().zip(read.by_ref()).collect();
    // What the batch answered of the parks that may lift, taken in the order
    // `lifting` holds them: the batch's iterator still has exactly that many
    // answers left, and an issue the question read answered first keeps that
    // answer rather than a second one for the same number.
    let lifted: BTreeMap<u64, Value> = lifting.into_iter().zip(read).collect();
    let board = src.board.as_mut().map(|b| b.as_mut() as &mut dyn Board);
    let states = blocker_reads(board, &q, &candidates, &comments, &asked_of);

    // The candidates of rule 6: what their start rests on. Membership of the
    // blocked batch is decided once, in `blocked_list`, and of the lifting
    // batch once, in `lifting_parks`, and the rule's own tests are those two
    // predicates, so the batches and the rule cannot disagree about an issue.
    for &n in &candidates {
        let park = store::park(&asked, n);
        let (shaped, _) = store::approval(&asked, n);
        let i = entry(&mut issues, n);
        i["park"] = park;
        i["approval"] = shaped;
        if !is_blocked(&q, n) {
            if i.get("comments").is_none() {
                if let Some(list) = lifted.get(&n) {
                    i["comments"] = list.clone();
                }
            }
            continue;
        }
        // The comments are the batch's, or the question read's when that read
        // answered the issue first; the one read paid for both.
        let read = comments.get(&n).cloned();
        let held = issues
            .get(&n.to_string())
            .and_then(|i| i.get("comments").cloned());
        let answer = read.as_ref().or(held.as_ref()).unwrap_or_else(|| {
            comments
                .get(&n)
                .expect("the batch answered every blocked candidate")
        });
        let own = crate::decide::named_blockers(answer);
        let i = entry(&mut issues, n);
        i["comments"] = read.or(held).expect("a blocked issue's comments were read");
        // A number GitHub gave no state for is absent, which is what decide
        // reads as "the state of #b could not be read": not the same as naming
        // no blocker at all, which would let the issue start.
        i["blockers"] = Value::Object(
            own.iter()
                .filter_map(|b| {
                    states
                        .get(b)
                        .map(|s| (b.to_string(), Value::String(s.clone())))
                })
                .collect(),
        );
    }
    // With the bot's id unread, a Retry ticked in a park's question proves
    // nothing: the comments of each candidate whose park may lift are a
    // failed read. After the blockers were read, so their states stand.
    if let Some(f) = &ids_unread {
        for &n in &candidates {
            let i = entry(&mut issues, n);
            if i.get("comments").is_some() && park_lifts(&i["park"]) {
                i["comments"] = queue_shapes::failed_read(f);
            }
        }
    }
    // A page cut right after the label the last start used still ends on an
    // application of it, which the guard above cannot tell from a whole one.
    let behind: Vec<u64> = q
        .open
        .iter()
        .filter(|o| candidates.contains(&o.number) && !dropped.contains(&o.number))
        .filter(|o| behind_last_start(&issues[&o.number.to_string()], &o.labels))
        .map(|o| o.number)
        .collect();
    // The whole history of each comes from the tickets port, the same read
    // the credit judge makes of a cut page.
    let answers = history_all(src.tickets.as_deref_mut(), src.mark_name, &who, &behind);
    for (n, r) in behind.iter().zip(answers) {
        issues[&n.to_string()]["events"] = r;
    }

    // What the parks owed a retry read of the issue.
    s["owed"] = json!(owed);
    // The issues this poll may begin a planning turn of, or that hold one.
    let may_plan = [
        ("plans", "number"),
        ("asking", "number"),
        ("plan_open", "issue"),
    ]
    .iter()
    .flat_map(|(list, key)| s[list].as_array().into_iter().flatten().map(|x| &x[*key]))
    .filter_map(Value::as_u64)
    .collect();
    s["plan_locks"] = json!(plan_locks(home, may_plan));

    if !c.branch_check.is_empty() {
        let host = src
            .code_host
            .as_mut()
            .map(|h| h.as_mut() as &mut dyn tehas_ports::CodeHost);
        let kept = crate::branch_red::kept(home, c);
        let check = super::checks::read(
            host,
            &c.branch,
            &c.branch_check,
            kept.as_ref(),
            &mut src.said,
        );
        s["checks"] = json!({"state": check.word(), "head": check.head()});
        if let crate::snapshot::Check::StillRed(r) = &check {
            s["checks"]["at"] = json!(r.at);
            s["checks"]["cut"] = json!(r.cut);
            s["checks"]["tip"] = json!(r.tip);
        }
    }
    let sessions: Vec<u64> = s["plan_open"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x["issue"].as_u64())
        .collect();
    let asking: BTreeSet<u64> = s["asking"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x["number"].as_u64())
        .collect();
    // What is owed of an issue the page left out, a retry or a refresh, is
    // spent for "closed" only on its own read.
    let owed_of: Vec<u64> = (s["owed"].as_array().into_iter().flatten())
        .filter_map(|p| p["issue"].as_u64())
        .chain(requests.iter().map(|(n, _)| *n))
        .collect();
    // What the retry rests on: the approval of the parked cycle's start. A second run of the store reads it for the issues the
    // reads above did not ask for: they only covered issues on the page.
    let todo: BTreeSet<u64> = (owed_of.iter().copied())
        .filter(|n| entry(&mut issues, *n).get("approval").is_none())
        .collect();
    let mut owed_reads: Vec<store::Read> = Vec::new();
    want(
        &mut owed_reads,
        todo.iter().copied().map(store::Read::Approval),
    );
    let mut owed_asked = store::Asked::empty();
    store::gather(calls, &mut owed_asked, &owed_reads);
    for n in &todo {
        let (shaped, _) = store::approval(&owed_asked, *n);
        entry(&mut issues, *n)["approval"] = shaped;
    }
    let ends = Ends {
        locks: &locks,
        marked: &q.closed_running,
        sessions: &sessions,
        owed: &owed_of,
        asking: &asking,
        left: &left,
    };
    let tickets = src.tickets.as_deref_mut();
    let (known, unread) = known_of(tickets, &q, unread, &ends, src.now, &mut src.said);
    s["known"] = known
        .into_iter()
        .map(|(n, (w, off))| {
            let v = match off {
                None => json!(w),
                Some(at) => json!({"state": w, "question_off": at}),
            };
            (n.to_string(), v)
        })
        .collect::<Map<String, Value>>()
        .into();
    let numbers: Vec<u64> = unread.keys().copied().collect();
    s["unread_ours"] = match pulls_unread {
        // Each may have a pull request of the factory's own.
        Some(_) => json!(numbers),
        None => json!(ours(calls, &numbers, &locks, &q, c)),
    };
    s["unread"] = json!(unread);
    let wanted = edit_wanted(&s, &q, &candidates);
    edit_histories(src.blueprints.as_deref_mut(), &mut issues, &who, &wanted);
    s["issues"] = Value::Object(issues);
    // Last, so the reads above still knew which issues ask: decide skips the
    // questions of a failed list and goes on with the poll.
    if let Some(f) = &ids_unread {
        s["asking"] = queue_shapes::failed_read(f);
    }
    Ok(s)
}

/// The issues the poll would end something of: the locks', the closed
/// ones still marked running, the open planning sessions' (with the issues
/// still asking a question), those owed something, and the leftovers'.
struct Ends<'a> {
    locks: &'a [u64],
    /// The closed issues the list gave as still marked running.
    marked: &'a [u64],
    sessions: &'a [u64],
    /// The issues owed a retry or a refresh.
    owed: &'a [u64],
    asking: &'a BTreeSet<u64>,
    left: &'a [u64],
}

/// What the snapshot's `known` says of one issue: the word of its read,
/// and for an open one when the question mark came off it.
type KnownEntry = (&'static str, Option<String>);

/// What the poll knows of the issues it would end something of (`Ends`).
/// One the queue's page gave is open; one it did not is read by its own
/// number (`own`), the locks first; the queue's unread tickets and the
/// failed own reads are unread, each with its line. A session's issue read
/// open and asking nothing has its history read for when the question mark
/// came off; one that fails leaves its line in `said`, not in `unread`, which
/// would hold the issue back. The snapshot's `known` and `unread`.
fn known_of(
    mut tickets: Option<&mut (dyn tehas_ports::Tickets + '_)>,
    q: &queue_shapes::Queue,
    unread: Vec<(u64, String)>,
    e: &Ends,
    now: i64,
    said: &mut Vec<String>,
) -> (BTreeMap<u64, KnownEntry>, BTreeMap<u64, String>) {
    let page: BTreeSet<u64> = q.open.iter().map(|o| o.number).collect();
    let queued: BTreeMap<u64, String> = unread.into_iter().collect();
    let off = |ns: &[u64]| -> Vec<u64> {
        ns.iter()
            .copied()
            .filter(|n| !page.contains(n) && !queued.contains_key(n))
            .collect()
    };
    let needs: Vec<u64> = off(e.locks)
        .into_iter()
        .chain(off(e.marked))
        .chain(off(e.sessions))
        .chain(off(e.owed))
        .collect();
    let asked = super::own::asked(&needs, &off(e.left), (now.max(0) as u64) / 60);
    let (answers, asking) = super::own::read_asking(tickets.as_deref_mut(), &asked, passing);
    let mut known = BTreeMap::new();
    for &n in e
        .locks
        .iter()
        .chain(e.marked)
        .chain(e.sessions)
        .chain(e.owed)
        .chain(e.left)
    {
        if page.contains(&n) {
            known.insert(n, ("open", None));
        } else if let Some(w) = answers.get(&n).and_then(super::own::Answer::word) {
            known.insert(n, (w, None));
        }
    }
    for &n in e.sessions {
        let open = page.contains(&n) || answers.get(&n) == Some(&super::own::Answer::Open);
        if !open || e.asking.contains(&n) || asking.contains(&n) {
            continue;
        }
        if let Some(at) = super::own::question_off(tickets.as_deref_mut(), n, now, said) {
            known.insert(n, ("open", Some(crate::decide::iso(at.max(0) as u64))));
        }
    }
    let mut lines = queued;
    for (n, a) in answers {
        if let super::own::Answer::Unread(why) = a {
            lines.insert(n, why);
        }
    }
    (known, lines)
}

/// The unread issues this host knows a cycle or a pull request of: one whose
/// cycle holds its lock, one the store has a start of, or one an open pull
/// request that may hold an issue (`own_pull`) names. Each may await its
/// merge. A store that does not answer leaves every one of them the host's.
/// With none unread the store is not asked.
fn ours(
    calls: &mut Calls,
    unread: &[u64],
    locks: &[u64],
    q: &queue_shapes::Queue,
    c: &Settings,
) -> Vec<u64> {
    if unread.is_empty() {
        return Vec::new();
    }
    let Some(started) = store::started(calls) else {
        return unread.to_vec();
    };
    let named: BTreeSet<u64> = mentions(q, c).into_values().flatten().collect();
    unread
        .iter()
        .copied()
        .filter(|n| locks.contains(n) || started.contains(n) || named.contains(n))
        .collect()
}

/// The open issues a rule may start or finish on an approval, and so whose
/// body edits after it are judged whole: the candidates and their epics, the
/// plans, the questions a ticked Retry starts, the finishes, the
/// refreshes asked for and the parks owed a cycle. Only one that was ever edited, as one with no edit
/// has no history to read.
fn edit_wanted(s: &Value, q: &queue_shapes::Queue, candidates: &[u64]) -> Vec<u64> {
    let mut want: BTreeSet<u64> = candidates.iter().copied().collect();
    for key in ["plans", "asking"] {
        want.extend(numbers(&s[key]));
    }
    let refreshes = s["refresh_requests"].as_array().into_iter().flatten();
    want.extend(refreshes.filter_map(Value::as_u64));
    let owed = s["owed"].as_array().into_iter().flatten();
    want.extend(owed.filter_map(|p| p["issue"].as_u64()));
    for o in &q.open {
        if has(&o.labels, crate::finish::LABEL) {
            want.insert(o.number);
        }
        if candidates.contains(&o.number) {
            if let Some(p) = o.node.pointer("/parent/number").and_then(Value::as_u64) {
                want.insert(p);
            }
        }
    }
    q.open
        .iter()
        .filter(|o| want.contains(&o.number))
        .filter(|o| {
            o.node
                .get("lastEditedAt")
                .and_then(Value::as_str)
                .is_some_and(|at| !at.is_empty())
        })
        .map(|o| o.number)
        .collect()
}

/// The most edits of a body the poll reads, the text as created besides:
/// a body edited more often holds as one whose history is cut.
const EDITS_MAX: u32 = 99;

/// The most questions one poll asks for the edit histories.
const EDIT_ASKS_MAX: usize = 20;

/// The answer of each issue asked for its edit history.
type Edits = Vec<(BlueprintNo, Got<tehas_ports::Whole<tehas_ports::Edit>>)>;

/// The edit histories of `nos`, in one question. Where its answer could not
/// be read, or gives some of them cut, each half of those is asked, so that
/// the issue it cannot be read for is found and the others have theirs. An
/// issue asked alone has the answer it was given. Those left after `EDIT_ASKS_MAX`
/// questions are unread, and the next poll asks for them again. Any other
/// failure is the answer for all.
fn edits_by_halves(
    nos: &[BlueprintNo],
    mut ask: impl FnMut(&[BlueprintNo]) -> Got<Edits>,
) -> Got<Edits> {
    let mut out = Edits::new();
    let mut left = std::collections::VecDeque::from([nos.to_vec()]);
    let mut asks = 0;
    while let Some(some) = left.pop_front() {
        if asks == EDIT_ASKS_MAX {
            let unread = Outcome::Unread(Unread::Malformed);
            out.extend(some.iter().map(|&no| (no, Err(unread.clone()))));
            continue;
        }
        asks += 1;
        let again = match ask(&some) {
            Ok(each) if some.len() < 2 => {
                out.extend(each);
                continue;
            }
            Ok(each) => {
                let cut = |got: &Got<_>| matches!(got, Err(Outcome::Unread(Unread::Cut)));
                let (again, given): (Edits, Edits) = each.into_iter().partition(|(_, g)| cut(g));
                out.extend(given);
                again.into_iter().map(|(no, _)| no).collect()
            }
            Err(Outcome::Unread(why)) if some.len() < 2 => {
                out.extend(some.iter().map(|&no| (no, Err(Outcome::Unread(why)))));
                continue;
            }
            Err(Outcome::Unread(_)) => some,
            Err(o) => return Err(o),
        };
        let (one, other) = again.split_at(again.len() / 2);
        left.extend(
            [one, other]
                .into_iter()
                .filter(|h| !h.is_empty())
                .map(<[_]>::to_vec),
        );
    }
    Ok(out)
}

/// The body edit history of each issue of `ns`, read through the
/// blueprints port (`edits_by_halves`) and put beside its last edit
/// (`board::history`). With no handle, it is a failed read. An ask of
/// several issues the site fails names none of them: each history says
/// `whole`, and the rules end the poll on it rather than hold one issue.
fn edit_histories(
    blueprints: Option<&mut (dyn tehas_ports::Blueprints + 'static)>,
    issues: &mut Map<String, Value>,
    who: &Who,
    ns: &[u64],
) {
    if ns.is_empty() {
        return;
    }
    let nos: Vec<BlueprintNo> = ns.iter().filter_map(|&n| BlueprintNo::new(n)).collect();
    let bound = Bound::new(EDITS_MAX).expect("a bound of no 0");
    let read = match blueprints {
        Some(b) => edits_by_halves(&nos, |nos| b.body_edits_together(nos, bound)),
        None => Err(Outcome::Unread(Unread::Malformed)),
    };
    let whole = read.is_err() && ns.len() > 1;
    for n in ns {
        let mut h = board::history(&read, *n, who);
        if whole {
            h["whole"] = Value::Bool(true);
        }
        let i = entry(issues, *n);
        if i["edit"].is_object() {
            i["edit"]["userContentEdits"] = h;
        }
    }
}

/// Whether `n` is held by `tehas:blocked` on the queue's page. The page is the
/// one source of the label, so an issue it did not answer for is not blocked:
/// it is read as no other rule reads it, rather than written as blocked with
/// nothing behind it.
fn is_blocked(q: &queue_shapes::Queue, n: u64) -> bool {
    q.open
        .iter()
        .any(|o| o.number == n && has(&o.labels, crate::decide::BLOCKED))
}

/// The blocked candidates of rule 6 whose comments the poll reads beside the
/// questions': each blocked one the question read does not already cover.
///
/// Membership is decided once, by `is_blocked`, so the batch and the rule that
/// consumes it cannot disagree about which issue is blocked. The page is the
/// one source of labels; an issue it did not answer for is not a blocked
/// candidate. An asking issue is read once, by the question read, but it stays
/// a candidate of rule 6: the rule writes its comments and its blockers from
/// the answer it already has.
fn blocked_list(q: &queue_shapes::Queue, candidates: &[u64], asking: &[u64]) -> Vec<u64> {
    candidates
        .iter()
        .copied()
        .filter(|n| is_blocked(q, *n) && !asking.contains(n))
        .collect()
}

/// Whether a Retry ticked in the park's question may lift `park`'s hold: the test rule 6 applies to a candidate, held here so the
/// batch of comment reads and the rule ask the same issues (#1773). The read
/// says nothing either way, so a park whose read failed is no park to lift on.
fn park_lifts(park: &Value) -> bool {
    park.is_object()
        && park.get("failed").is_none()
        && park.get("question").is_some_and(|q| !q.is_null())
}

/// The unblocked candidates of rule 6 whose comments the poll reads beside the
/// questions': each unblocked one the question read does not already cover, and
/// whose park may lift. Membership is decided once, by `park_lifts`, so the
/// batch and the rule that consumes it cannot disagree about which issue's park
/// may lift. An asking issue is read once, by the question read.
fn lifting_parks(
    asked: &store::Asked,
    q: &queue_shapes::Queue,
    candidates: &[u64],
    asking: &[u64],
) -> Vec<u64> {
    candidates
        .iter()
        .copied()
        .filter(|n| {
            !is_blocked(q, *n) && !asking.contains(n) && park_lifts(&store::park(asked, *n))
        })
        .collect()
}

/// The states of the blockers the blocked candidates' comments name, in one
/// read of the board for the union of them (#1161), in the words decide
/// reads: OPEN, CLOSED or MERGED.
///
/// The comment read answers every number it was given, in order, so a missing
/// answer is a broken contract rather than a value to paper over. The union
/// covers what the whole queue names, including the issues whose comments the
/// question read gave. A queue that names no blocker is a list of none, and
/// the poll pays no call for it. A number the board did not answer, and every
/// number where the wiring made no board, is absent, which is what decide
/// reads as "unreadable". More than `ALL_MAX` (1000) distinct blockers are
/// all `Unread(Cut)` at the board, so every issue they hold stays held.
fn blocker_reads(
    board: Option<&mut dyn Board>,
    q: &queue_shapes::Queue,
    candidates: &[u64],
    comments: &BTreeMap<u64, Value>,
    asked_of: &BTreeMap<u64, Value>,
) -> BTreeMap<u64, String> {
    let mut union: Vec<u64> = Vec::new();
    for n in candidates {
        if !is_blocked(q, *n) {
            continue;
        }
        let Some(answer) = comments.get(n).or_else(|| asked_of.get(n)) else {
            continue;
        };
        union.extend(crate::decide::named_blockers(answer));
    }
    union.sort_unstable();
    union.dedup();
    let numbers: Vec<NonZeroU64> = union.into_iter().filter_map(NonZeroU64::new).collect();
    let Some(board) = board.filter(|_| !numbers.is_empty()) else {
        return BTreeMap::new();
    };
    board
        .as_blockers(&numbers)
        .into_iter()
        .filter_map(|(n, b)| {
            let word = match b.ok()?.state {
                BlockerState::Open => "OPEN",
                BlockerState::Closed => "CLOSED",
                BlockerState::Merged => "MERGED",
            };
            Some((n.get(), word.to_string()))
        })
        .collect()
}

/// Whether the poll could start a cycle but for a push fault: not paused, and
/// an issue ready, approved by `tehas start`, or with a request for a refresh.
/// A poll that can start nothing has no push to ask about.
pub fn may_start(s: &Value) -> bool {
    let waiting = |k: &str| s[k].as_array().is_some_and(|a| !a.is_empty());
    !paused(s)
        && ["ready", "host_starts", "refresh_requests"]
            .into_iter()
            .any(waiting)
}

/// Whether the poll stops at the pause, as decide finds it: this host's
/// flag, and nothing else.
fn paused(s: &Value) -> bool {
    !s["pause_flag"].is_null()
}

/// Whether a pull request may hold an issue: its branch is in the product
/// repository and the factory or an allowed account opened it. Anyone can open
/// a pull request from a fork with any body, so no other one holds an issue.
/// tehas_core holds the rule, which `tehas-cycle finish` reads too.
fn own_pull(p: &Value, c: &Settings) -> bool {
    tehas_core::accounts::own_pull(p, &c.repo, &c.bot_login, |a| c.allowed(a))
}

/// The numbers each open pull request that may hold an issue (`own_pull`)
/// names with a closing keyword in its description, by pull request.
fn mentions(q: &queue_shapes::Queue, c: &Settings) -> BTreeMap<u64, Vec<u64>> {
    q.open_pulls
        .as_ref()
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|p| own_pull(p, c))
        .filter_map(|p| {
            let pr = p.get("number").and_then(Value::as_u64)?;
            // A body of no shape a rule reads, none or absent, is a description
            // that closes nothing.
            let body = p.get("body").and_then(Value::as_str).unwrap_or("");
            Some((pr, closing_numbers(body)))
        })
        .collect()
}

/// Which open pull requests name an open issue with a closing keyword in their
/// own description, written to `pulls_name` of the snapshot by issue number,
/// and the link the code host's handle gives each named pull request, written
/// to `pulls_link` by pull request: where a handle stands, rule 6 takes the
/// address from it rather than spell it.
///
/// A body is read once per keyword it holds, not once per open issue: a page of
/// 25 issues over 100 bodies is 2500 matches otherwise, and most descriptions
/// hold no keyword at all. The nodes are what the page answered: a list of no
/// shape a rule reads holds nothing, and no issue is held on a body no poll read.
fn names_from_bodies(
    s: &mut Value,
    q: &queue_shapes::Queue,
    c: &Settings,
    host: Option<&(dyn tehas_ports::CodeHost + '_)>,
) {
    let mentions = mentions(q, c);
    let mut names: Map<String, Value> = Map::new();
    let mut named: BTreeSet<u64> = BTreeSet::new();
    for o in &q.open {
        let hits: Vec<u64> = mentions
            .iter()
            .filter(|(pr, hits)| **pr != o.number && hits.contains(&o.number))
            .map(|(pr, _)| *pr)
            .collect();
        if !hits.is_empty() {
            named.extend(hits.iter().copied());
            names.insert(o.number.to_string(), json!(hits));
        }
    }
    // The pull request is a change of the code host: its handle holds the
    // link the change's own read gives, made without a request. A handle that
    // stands nowhere, or one that cannot link the pull request, writes
    // nothing: rule 6 then spells the address as it did before the handle
    // carried it.
    let mut links: Map<String, Value> = Map::new();
    if let Some(h) = host {
        for pr in named {
            let Some(no) = tehas_ports::ChangeNo::new(pr) else {
                continue;
            };
            let what = tehas_ports::Cite::Change(tehas_ports::Ref::Here(no));
            if let Some(link) = h.link(&what) {
                links.insert(pr.to_string(), json!(link.as_str()));
            }
        }
    }
    if !names.is_empty() {
        s["pulls_name"] = Value::Object(names);
    }
    if !links.is_empty() {
        s["pulls_link"] = Value::Object(links);
    }
}

/// Whether the newest application of a start label the issue carries is no
/// newer than the approval its last start used. That start took the label off,
/// so the label on the issue was applied again since, and the timeline that
/// does not show it was cut.
fn behind_last_start(issue: &Value, labels: &[String]) -> bool {
    let Some(used) = issue
        .pointer("/approval/at")
        .and_then(Value::as_str)
        .and_then(tehas_core::time::from_iso)
    else {
        return false;
    };
    let Events::Read(ev) = Events::parse(&issue["events"]) else {
        return false;
    };
    ["tehas:ready", crate::decide::BLOCKED]
        .iter()
        .filter(|l| has(labels, l))
        .any(|l| {
            let (_, at) = tehas_core::events::label_actor(&ev, l);
            tehas_core::time::from_iso(&at).is_some_and(|t| t <= used)
        })
}

/// The open pull requests carrying the refreshing mark, as the answer of
/// `gh pr list` gave them, in the words of the page: one read of the board
/// answers the list. A handle the wiring made none of, or a read the site
/// refused, is the failed list the clean-up says once and the poll goes on.
fn refreshing_list(
    board: Option<&mut (dyn tehas_ports::Board + '_)>,
    mark_name: crate::apply::MarkName,
) -> Value {
    let Some(b) = board else {
        return json!({"failed": true});
    };
    let ask = tehas_ports::ChangeAsk {
        filter: tehas_ports::ChangeFilter {
            states: tehas_ports::ChangeStates::Open,
            carrying: vec![tehas_ports::Mark::State(tehas_ports::State::Refreshing)],
            ..Default::default()
        },
        files: None,
        closing: false,
        siblings: None,
        activity: None,
    };
    let bound = tehas_ports::Bound::new(1000).expect("1000 is a bound");
    match again(|| b.open_changes(&ask, bound)) {
        Ok(items) => Value::Array(board::refreshing_items(items.items(), &mark_name)),
        Err(_) => json!({"failed": true}),
    }
}

/// The label events of several pull requests, one read of the code host
/// each, in the REST shape the rules read. A read that failed or came back
/// holding more than it took is the failed answer the gh read gave.
fn activity_all(
    mut host: Option<&mut (dyn tehas_ports::CodeHost + '_)>,
    mark_name: crate::apply::MarkName,
    ns: &[u64],
) -> Vec<Value> {
    ns.iter()
        .map(|n| {
            let Some(h) = host.as_deref_mut() else {
                return json!({"failed": true});
            };
            let Some(no) = tehas_ports::ChangeNo::new(*n) else {
                return json!({"failed": true});
            };
            match again(|| h.activity(no, tehas_ports::Window::Whole(tehas_ports::ALL_MAX))) {
                Ok(took) if !took.more => board::change_activity(&took.items, &mark_name),
                _ => json!({"failed": true}),
            }
        })
        .collect()
}

/// The whole label history of several issues, one read of the tickets port
/// each, in the REST shape the rules read: the same read the credit judge
/// makes of a page the queue cut short, owned by `credit`.
fn history_all(
    mut tickets: Option<&mut (dyn tehas_ports::Tickets + '_)>,
    mark_name: crate::apply::MarkName,
    who: &Who,
    ns: &[u64],
) -> Vec<Value> {
    ns.iter()
        .map(|n| {
            let got = NonZeroU64::new(*n)
                .and_then(|no| tickets.as_deref_mut().map(|t| credit::whole_history(t, no)));
            match page_events(&got) {
                Some(items) => queue_shapes::events(&json!({queue_shapes::TIMELINE: {"nodes":
                    board::event_nodes(items, who, &mark_name)}})),
                None => json!({"failed": true}),
            }
        })
        .collect()
}

/// One pull request as the code host answers it, in the shape the refresh
/// rules read: the closing information of the board's open work the queue
/// read holds. A read the site refused carries the outcome's line, as a
/// failed gh call carried its own.
fn pull_from_host(
    host: Option<&mut (dyn tehas_ports::CodeHost + '_)>,
    work: &tehas_ports::OpenWork,
    words: &board::Words,
    pr: u64,
) -> Value {
    let Some(h) = host else {
        return json!({"failed": true});
    };
    let Some(no) = tehas_ports::ChangeNo::new(pr) else {
        return json!({"failed": true});
    };
    let bound = tehas_ports::Bound::new(u32::MAX).expect("a count is a bound");
    match again(|| h.change(no, bound)) {
        Ok(ch) => board::pull(&ch.digest, work, words),
        Err(o) => json!(FailedRead::of(&o)),
    }
}

fn numbers(list: &Value) -> Vec<u64> {
    list.as_array()
        .map(|a| a.iter().filter_map(|i| i["number"].as_u64()).collect())
        .unwrap_or_default()
}

fn entry(issues: &mut Map<String, Value>, n: u64) -> &mut Value {
    issues.entry(n.to_string()).or_insert_with(|| json!({}))
}

/// The bot's changes as the snapshot lists them, updated since `since`,
/// the earliest start of a running cycle: none when no cycle has a start
/// on record, as none of them can be stopped for its change; the failed
/// mark when the code host gave no whole list.
fn bot_prs(host: Option<&mut (dyn tehas_ports::CodeHost + '_)>, since: Option<u64>) -> Value {
    let Some(since) = since else {
        return json!([]);
    };
    let Some(list) = super::own::bot_changes(host, since as i64, passing) else {
        return json!({"failed": true});
    };
    list.iter()
        .map(|d| {
            let created = tehas_core::time::iso(d.created.secs());
            json!({"url": d.link.as_str(), "state": board::state_word(&d.state),
                "headRefName": d.head.as_str(), "createdAt": created})
        })
        .collect()
}

/// The planning locks of `issues` no turn can take now, each with since when
/// it is held, None where it cannot be read.
fn plan_locks(home: &Path, issues: BTreeSet<u64>) -> BTreeMap<u64, Option<String>> {
    let held = |n: u64| {
        let lock = Home::new(home).plan_file(n, ".lock");
        match tehas_core::lock::probe(&lock) {
            Probe::Absent | Probe::Free => None,
            Probe::Held => Some(Some(tehas_core::lock::since(&lock).unwrap_or_default())),
            Probe::Unknown(_) => Some(None),
        }
    };
    issues
        .into_iter()
        .filter_map(|n| Some((n, held(n)?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read::board;
    use crate::read::models::Models;
    use crate::read::run;
    use std::time::Duration;
    use tehas_ports::fake::World;
    use tehas_ports::{Mark, TicketKey};

    /// Each issue the board cut is read again from its labels, its history
    /// said cut, up to the poll's cap of such reads; one whose second read
    /// fails too, and each past the cap, stays the board's cut item
    /// (#5657).
    #[test]
    fn a_cut_issue_is_read_again_from_its_labels_up_to_the_cap() {
        use tehas_ports::{Act, Actor, Caller, Scope, Site, Whole};
        let max = LABEL_READS_MAX as u64;
        let world = (1..=max).fold(World::new().named("acme/widget"), |w, n| {
            w.ticket(n, |t| t.title("t").mark(Mark::Act(Act::Approve)))
        });
        let mut board = tehas_ports::fake::FakeSite::new(&world)
            .board(&Actor::Ours(Scope::Full), Caller::new("test"))
            .unwrap();
        // #99 is no issue of the site: its second read fails too.
        let key = |n: u64| TicketKey::Number(NonZeroU64::new(n).unwrap());
        let cut = || Err(Outcome::Unread(Unread::Cut));
        let mut work = tehas_ports::OpenWork::default();
        work.items = Whole::new(
            std::iter::once(99)
                .chain(1..=max)
                .map(|n| (key(n), cut()))
                .collect(),
        );
        let mut said = Vec::new();
        let got = from_labels(board.as_mut(), work, None, &mut said);
        let items = got.items.items();
        assert_eq!(items[0], (key(99), cut()));
        for (k, item) in &items[1..max as usize] {
            let item = item.as_ref().unwrap_or_else(|o| panic!("{k:?}: {o:?}"));
            assert!(item.ticket.history.more, "{k:?}: its history is said cut");
            assert!(item.ticket.history.items.is_empty(), "{k:?}");
            assert_eq!(item.ticket.digest.marks, vec![Mark::Act(Act::Approve)]);
        }
        assert_eq!(items[max as usize], (key(max), cut()), "past the cap");
        assert_eq!(said.len(), max as usize - 1, "{said:?}");
        assert_eq!(
            said[0],
            "the board could not read #1 whole: it is read from its labels, and none of them is credited unless its own history reads whole"
        );
    }

    /// An issue whose second read is cut too, as one with more open pull
    /// requests than a read holds, stays the board's cut item: nothing is
    /// said of its labels, and it starts nothing.
    #[test]
    fn an_issue_cut_twice_stays_unread() {
        use tehas_ports::fake::{BoardOp, FakeSite, Fault, Faulty, Op};
        use tehas_ports::{Act, Actor, Caller, Scope, Site, Whole};
        let world = World::new()
            .named("acme/widget")
            .ticket(1, |t| t.title("t").mark(Mark::Act(Act::Approve)));
        let mut board = Faulty::new(FakeSite::new(&world))
            .on(Op::Board(BoardOp::WorkItem), Fault::Cut)
            .board(&Actor::Ours(Scope::Full), Caller::new("test"))
            .unwrap();
        let key = TicketKey::Number(NonZeroU64::new(1).unwrap());
        let cut = vec![(key, Err(Outcome::Unread(Unread::Cut)))];
        let mut work = tehas_ports::OpenWork::default();
        work.items = Whole::new(cut.clone());
        let mut said = Vec::new();
        let got = from_labels(board.as_mut(), work, None, &mut said);
        assert_eq!(got.items.items(), cut);
        assert!(said.is_empty(), "{said:?}");
    }

    /// No read of a poll asks for the kind a move comes as yet: an adapter
    /// that does not serve it refuses the read, and the queue is one read of
    /// every open issue.
    #[test]
    fn no_history_the_poll_asks_for_names_the_unknown_kind() {
        use tehas_ports::HappenedKind;
        let queue = queue_history();
        assert!(!queue.is_empty());
        assert!(queue.iter().all(|(k, _)| *k != HappenedKind::Unknown));
        assert!(!super::super::credit::HISTORY_KINDS.contains(&HappenedKind::Unknown));
    }

    /// Both reads of a history ask for its reopenings: without them an epic
    /// that was closed and opened again would keep its approval.
    #[test]
    fn every_history_the_poll_asks_for_names_the_reopenings() {
        use tehas_ports::HappenedKind;
        let queue = queue_history();
        assert!(queue.iter().any(|(k, _)| *k == HappenedKind::Reopened));
        assert!(super::super::credit::HISTORY_KINDS.contains(&HappenedKind::Reopened));
    }

    /// The page shows a whole history it read, refuses one that failed,
    /// and refuses one that came back holding more than it took: the
    /// judge reads that answer as a cut history, and the page does not
    /// show it as whole.
    #[test]
    fn the_events_answer_refuses_a_history_holding_more_than_it_took() {
        let mark_name = &|_: &Mark| String::new();
        let answer = |got: &Option<Got<Took<TicketEvent>>>| match page_events(got) {
            Some(items) => queue_shapes::events(&json!({queue_shapes::TIMELINE: {"nodes":
                board::event_nodes(items, &Who::app("tehas-bot"), mark_name)}})),
            None => json!({"failed": true}),
        };
        let mut took = Took::default();
        took.more = false;
        assert!(answer(&Some(Ok(took))).is_array());
        let mut took = Took::default();
        took.more = true;
        assert_eq!(answer(&Some(Ok(took))), json!({"failed": true}));
        assert_eq!(
            answer(&Some(Err(Outcome::Unread(Unread::Cut)))),
            json!({"failed": true})
        );
        assert_eq!(answer(&None), json!({"failed": true}));
    }

    /// The edit history is read only of an edited issue a rule may start,
    /// a question whose Retry box may be ticked among them.
    #[test]
    fn the_edit_history_is_asked_of_the_edited_issues_that_may_start() {
        use tehas_ports::{Act, Mark, MarkName, State};
        let marks = [
            (3, Mark::Act(Act::Approve), true),
            (4, Mark::Act(Act::Approve), false),
            (5, Mark::Project(MarkName::new("bug").unwrap()), true),
            (6, Mark::Act(Act::Plan), true),
            (7, Mark::Act(Act::Finish), true),
            (8, Mark::State(State::NeedsPerson), true),
            (9, Mark::Epic, true),
            (10, Mark::State(State::AwaitingMerge), true),
            (11, Mark::State(State::Question), true),
        ];
        let mut world = World::new();
        for (n, mark, _) in &marks {
            world = world.ticket(*n, |t| t.mark(mark.clone()));
        }
        // #9 is the parent of #3.
        let world = world.ticket(9, |t| t.part(TicketKey::Number(3.try_into().unwrap())));
        world.advance(60);
        for (n, _, edited) in &marks {
            if *edited {
                world.edit_elsewhere(&world.key(*n), "edited", "alice");
            }
        }
        let q = queue_shapes::Queue {
            open: board::fake::page(&world),
            closed_running: Vec::new(),
            open_pulls: None,
            issue_types: None,
            labels: None,
        };
        let s = json!({"plans": [{"number": 6}],
            "owed": [{"issue": 8}], "asking": [{"number": 11}],
            "refresh_requests": []});
        assert_eq!(edit_wanted(&s, &q, &[3, 4]), [3, 6, 7, 8, 9, 11]);
        // The history of an issue whose refresh was asked for is read too.
        let mut s = s;
        s["refresh_requests"] = json!([10]);
        assert_eq!(edit_wanted(&s, &q, &[3, 4]), [3, 6, 7, 8, 9, 10, 11]);
    }

    /// With no board from the wiring, a blocker the comments name has no
    /// state, which decide reads as unreadable and holds. The same reads on
    /// a board answer it.
    #[test]
    fn no_board_leaves_every_blocker_unread() {
        let q = queue_shapes::Queue {
            open: vec![queue_shapes::Open {
                number: 21,
                labels: vec![crate::decide::BLOCKED.to_string()],
                node: Value::Null,
            }],
            closed_running: Vec::new(),
            open_pulls: None,
            issue_types: None,
            labels: None,
        };
        // The blocked world's comment of #21, which names #11.
        let comments = BTreeMap::from([(21, world()["comments"]["21"].clone())]);
        let none = BTreeMap::new();
        assert!(blocker_reads(None, &q, &[21], &comments, &none).is_empty());
        let mut board = Board::of(&World::new(), &json!({"11": "OPEN"}));
        assert_eq!(
            blocker_reads(Some(&mut board), &q, &[21], &comments, &none),
            BTreeMap::from([(11, "OPEN".to_string())])
        );
    }

    #[test]
    fn a_merged_change_is_read_as_merged() {
        let q = queue_shapes::Queue {
            open: vec![queue_shapes::Open {
                number: 21,
                labels: vec![crate::decide::BLOCKED.to_string()],
                node: Value::Null,
            }],
            closed_running: Vec::new(),
            open_pulls: None,
            issue_types: None,
            labels: None,
        };
        // The blocked world's comment of #21, which names #11.
        let comments = BTreeMap::from([(21, world()["comments"]["21"].clone())]);
        let mut board = Board::of(&World::new(), &json!({"11": "MERGED"}));
        assert_eq!(
            blocker_reads(Some(&mut board), &q, &[21], &comments, &BTreeMap::new()),
            BTreeMap::from([(11, "MERGED".to_string())])
        );
    }

    /// The edit histories are read through the blueprints port, in one ask
    /// for the issues wanted, and put beside each one's last edit; a read
    /// the port fails, or one with no handle, is a failed history.
    #[test]
    fn the_edit_histories_are_read_through_the_blueprints_port() {
        use tehas_ports::fake::{BlueprintsOp, FakeSite, Fault, Faulty, Op};
        use tehas_ports::{Actor, Blueprints, Caller, Depth, MarkerEdit, Scope, Site};
        let world = World::new().ticket(7, |t| t.text("a body"));
        let site = FakeSite::new(&world);
        let by = Actor::Ours(Scope::Full);
        let mut writes = site.blueprint_writes(&by, Caller::new("test")).unwrap();
        let no = BlueprintNo::new(7).unwrap();
        world.advance(60);
        let rev = writes
            .blueprint(no, Depth::Cut { notes: 0 })
            .unwrap()
            .revision;
        writes
            .edit(no, None, Some("edited"), &MarkerEdit::default(), &rev)
            .unwrap();
        let read = |b: Option<&mut (dyn Blueprints + 'static)>| {
            let mut issues = Map::new();
            for n in [7, 8] {
                entry(&mut issues, n)["edit"] = json!({});
            }
            edit_histories(b, &mut issues, &Who::app("tehas-bot"), &[7]);
            assert_eq!(issues["8"]["edit"], json!({}), "only the issues asked");
            issues["7"]["edit"]["userContentEdits"].clone()
        };
        let mut handle = site.blueprints(&by, Caller::new("test")).unwrap();
        let h = read(Some(handle.as_mut()));
        assert_eq!(h["totalCount"], json!(1), "{h}");
        assert_eq!(
            h["nodes"][0]["editedAt"],
            json!(tehas_core::time::iso(world.now().secs()))
        );
        assert!(h["nodes"][0]["editor"]["login"].is_string(), "{h}");
        let faulty = Faulty::new(FakeSite::new(&world)).on(
            Op::Blueprints(BlueprintsOp::BodyEditsOf),
            Fault::Unreachable,
        );
        let mut handle = faulty.blueprints(&by, Caller::new("test")).unwrap();
        assert_eq!(read(Some(handle.as_mut()))["failed"], json!(true));
        assert_eq!(read(None)["failed"], json!(true));
    }
    use crate::snapshot::{ClosingPr, Snapshot};

    /// What separates two calls in a stub's record: a word of nothing that no
    /// argument of a real gh or store call contains, named once so that neither
    /// the body of a stub nor the reader of the record spells an escape.
    const RECORD_SEP: &str = "»tehas-record«";
    /// The one `pi-spec v1` block the release's one driver reads to choose
    /// lean: an issue whose cycle may start carries it in its text.
    const SPEC: &str = "```pi-spec v1\n{\"intent\":\"faster search\"}\n```";
    /// Separates the verb `batch` from the request it was given on standard
    /// input, inside one record of the store's calls.
    const REQUEST_SEP: &str = "«tehas-request»";
    /// Ends the request of a run of the batch, where the verb of the call whose
    /// record follows the run begins.
    const RUST_SEP: &str = "«tehas-rust»";

    /// The board of a case on the ports' fake: its queue reads come from
    /// `queue`, and its tickets the blockers of `states` (a number and OPEN
    /// or CLOSED, or MERGED for a merged change), each `as_blockers` it is
    /// asked kept in `asked`, and each `open_changes` it is asked, by the
    /// words of its filter, in `changes`.
    struct Board {
        queue: Box<dyn tehas_ports::Board + Send>,
        blockers: Box<dyn tehas_ports::Board + Send>,
        asked: std::sync::Arc<std::sync::Mutex<Vec<Vec<u64>>>>,
        changes: std::sync::Arc<std::sync::Mutex<Vec<Vec<String>>>>,
    }

    /// The board of a case: the queue's, and the blockers' states of the
    /// `states` answer `host` wrote beside the programs.
    fn test_board(queue: &World, dir: &Path) -> Board {
        let states = std::fs::read_to_string(dir.join(".states"))
            .ok()
            .map(|s| serde_json::from_str(&s).unwrap())
            .unwrap_or(Value::Null);
        Board::of(queue, &states)
    }

    impl Board {
        fn of(queue: &World, states: &Value) -> Self {
            use tehas_ports::{Actor, Caller, CloseReason, Scope, Site};
            let blocker_world =
                states
                    .as_object()
                    .into_iter()
                    .flatten()
                    .fold(World::new(), |w, (n, state)| {
                        let n = n.parse().unwrap();
                        match state.as_str() {
                            Some("MERGED") => w.change(n, &format!("change-{n}"), |c| {
                                c.state(tehas_ports::ChangeState::Merged {
                                    at: tehas_ports::At::new(1_767_225_600),
                                    by: None,
                                    commit: None,
                                })
                            }),
                            Some("CLOSED") => w.ticket(n, |t| t.closed(CloseReason::Done)),
                            _ => w.ticket(n, |t| t),
                        }
                    });
            let (by, caller) = (Actor::Ours(Scope::Full), Caller::new("test"));
            Self {
                queue: tehas_ports::fake::FakeSite::new(queue)
                    .board(&by, caller)
                    .unwrap(),
                blockers: tehas_ports::fake::FakeSite::new(&blocker_world)
                    .board(&by, caller)
                    .unwrap(),
                asked: Default::default(),
                changes: Default::default(),
            }
        }
    }

    impl tehas_ports::Reports for Board {
        fn take_reports(&mut self) -> tehas_ports::Got<Vec<tehas_ports::Report>> {
            let mut r = self.queue.take_reports()?;
            r.extend(self.blockers.take_reports()?);
            Ok(r)
        }
    }

    impl tehas_ports::Board for Board {
        fn as_blockers(
            &mut self,
            numbers: &[NonZeroU64],
        ) -> Vec<(NonZeroU64, tehas_ports::Got<tehas_ports::Blocker>)> {
            let asked = numbers.iter().map(|n| n.get()).collect();
            self.asked.lock().unwrap().push(asked);
            self.blockers.as_blockers(numbers)
        }

        fn open_work(
            &mut self,
            ask: &tehas_ports::BoardAsk,
            bound: tehas_ports::Bound,
        ) -> tehas_ports::Got<tehas_ports::OpenWork> {
            self.queue.open_work(ask, bound)
        }

        fn work_item(
            &mut self,
            key: &TicketKey,
            ask: &tehas_ports::BoardAsk,
        ) -> tehas_ports::Got<tehas_ports::WorkItem> {
            self.queue.work_item(key, ask)
        }

        fn closed_work(
            &mut self,
            ask: &tehas_ports::BoardAsk,
            since: tehas_ports::At,
            bound: tehas_ports::Bound,
        ) -> tehas_ports::Got<
            tehas_ports::Whole<(TicketKey, tehas_ports::Got<tehas_ports::WorkItem>)>,
        > {
            self.queue.closed_work(ask, since, bound)
        }

        fn target_work(
            &mut self,
            ask: &tehas_ports::BoardAsk,
            target: &tehas_ports::TargetId,
            bound: tehas_ports::Bound,
        ) -> tehas_ports::Got<
            tehas_ports::Whole<(TicketKey, tehas_ports::Got<tehas_ports::WorkItem>)>,
        > {
            self.queue.target_work(ask, target, bound)
        }

        fn open_changes(
            &mut self,
            ask: &tehas_ports::ChangeAsk,
            bound: tehas_ports::Bound,
        ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::ChangeItem>> {
            let words = ask
                .filter
                .carrying
                .iter()
                .map(|m| format!("{m:?}"))
                .collect();
            self.changes.lock().unwrap().push(words);
            self.queue.open_changes(ask, bound)
        }
    }

    /// The tickets of the blocked world on the ports' fake: #21, #22 and #23,
    /// filed by alice and blocked by her. The board's answer carries the
    /// label's event, so the poll trusts it: no read by name is paid for
    /// these issues. This world is the queue: what a case adds to it is on
    /// the queue, and what it leaves out is not.
    fn blocked() -> World {
        blocked_of(&[21, 22, 23])
    }

    /// `blocked` with the given issues alone.
    /// Named for the setting's repository: the poll reads the project's name
    /// from the code host's facts and the rules hold a poll whose name
    /// disagrees with the setting.
    fn blocked_of(numbers: &[u64]) -> World {
        use tehas_ports::{Act, At};
        let blocked = World::new().named("acme/widget");
        blocked.set_now(At::new(
            tehas_core::time::from_iso("2026-10-02T00:00:00Z").unwrap(),
        ));
        numbers.iter().fold(blocked, |w, n| {
            let n = *n;
            w.ticket(n, |t| {
                t.title(&format!("issue {n}"))
                    .text(&format!("a body\n\n{SPEC}"))
                    .author("alice")
                    .act(Act::Block, "alice")
            })
        })
    }

    /// The world of a poll beside its queue: issues #21, #22 and #23 are on
    /// the queue in `blocked`, all carrying `tehas:blocked`, and their newest
    /// comment holds each one here. #21 names #11, #22 names #11 and #12, and
    /// #23 names #13 alone: a blocker no other issue names, so a per-issue
    /// blocker read costs calls that a merged one does not. The board's answer
    /// gives the label's event, so the poll trusts it and pays no read by name
    /// for these issues.
    fn world() -> Value {
        let comment = |body: &str| {
            json!({"data": {"repository": {"issue": {"comments": {"nodes": [
                {"databaseId": 500, "author": {"login": "tehas-bot"}, "body": body,
                 (comments::CREATED_AT): "2026-10-03T00:00:00Z", "lastEditedAt": null, "editor": null,
                 "userContentEdits": {"totalCount": 0, "nodes": []}}
            ]}}}}})
        };
        json!({
            // The three issues are the candidates of rule 6.
            "blocked": [{"number": 21, "labels": [{"name": crate::decide::BLOCKED}]},
                        {"number": 22, "labels": [{"name": crate::decide::BLOCKED}]},
                        {"number": 23, "labels": [{"name": crate::decide::BLOCKED}]}],
            "comments": {"21": comment("<!-- tehas:blocked by=11 -->"),
                         "22": comment("<!-- tehas:blocked by=11,12 -->"),
                         "23": comment("<!-- tehas:blocked by=13 -->")},
            // The blockers' states, as the board's tickets.
            "states": {"11": "OPEN", "12": "CLOSED", "13": "OPEN"}
        })
    }

    /// One answer of the world, as the file the stub reads for it.
    fn fixture(dir: &Path, name: &str, v: &Value) {
        std::fs::write(dir.join(format!(".{name}")), v.to_string()).unwrap();
    }

    /// The home of a case. `broken` names issues whose comments the site
    /// refuses to give; the queue is told of them in `seed`, not here.
    fn host(world: &Value) -> tehas_core::testdir::TestDir {
        let dir = tehas_core::testdir::TestDir::new("build-poll");
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        std::fs::create_dir_all(Home::new(&*dir).cycles_dir()).unwrap();
        std::fs::create_dir_all(Home::new(&*dir).state(State::Refreshes)).unwrap();
        std::fs::create_dir_all(dir.join("logs")).unwrap();

        std::fs::write(
            dir.join("store-words"),
            ["plan-show", "history-show", "park-show"].join("\n"),
        )
        .unwrap();
        // `account-ids`: the file's text, and "unreadable" puts a directory at
        // its name.
        if world["account-ids"] == "unreadable" {
            std::fs::create_dir_all(Home::new(&*dir).state(State::AccountIds)).unwrap();
        } else if let Some(text) = world["account-ids"].as_str() {
            std::fs::write(Home::new(&*dir).state(State::AccountIds), text).unwrap();
        }
        // `parks`: the store's answer of `park-show <n>`, as its park.
        for (n, park) in world["parks"].as_object().into_iter().flatten() {
            let said = json!({"api": 1, "ok": true, "verb": "park-show", "park": park});
            std::fs::write(dir.join(format!(".park-show-{n}")), said.to_string()).unwrap();
        }
        // `approvals`: the store's answer of `approval-current <n>`, as its line.
        for (n, said) in world["approvals"].as_object().into_iter().flatten() {
            std::fs::write(
                dir.join(format!(".approval-current-{n}")),
                said.as_str().unwrap_or(""),
            )
            .unwrap();
        }
        fixture(&dir, "states", &world["states"]);

        // The gh stub only records and fails: the poll asks the ports, and a
        // call that came back to a gh process is a read that should not have
        // been made.
        stub(
            &dir.join("bin"),
            "gh",
            "printf 'the poll asked gh: %s\\n' \"$line\" >&2\nanswer 1",
        );
        // The store says it holds nothing. `batch` answers its own request the
        // way the store does: the shape of that answer is the store's contract,
        // tested beside the store, so here a quiet host's store is enough. The
        // words the store is asked by are held in `store-words` so that a case
        // can widen them without a second place to edit.
        let store_body = String::from(
            r#"# `batch` is the one verb whose request is on standard input rather than in
# the arguments, as `store batch` reads it, so the request is taken from there
# and the words of the call are just the verb.
case "$line" in
  batch*) req=$(mktemp "$here/../store-req.XXXXXX")
    # The request arrives on the poll's standard input, after the verb: read whole
    # here, appended to the record of the call the header opened, and kept for the
    # answer below. The separators are substituted by `stub`, so the answer of a
    # run cannot write one of them itself.
    read -r batch_request
    printf '%s' "{sep}{req}$batch_request{rust}" >>"$here/{name}-calls"
    printf '%s' "$batch_request" >"$req"
    acc=[]
    # One answer per call of the request, in its order. A record a case wrote
    # beside the programs, named for the verb and its number, answers that call
    # with the very bytes the single call would have printed; a call with no
    # record of its own gets the quiet answer this host has always given. The
    # line goes into the answer as text, as `store batch` puts a verb's line in
    # `out` -- which is why the record's bytes are handed to `jq` as an argument
    # rather than read by it, and are not parsed on the way.
    n=$(jq 'length' "$req")
    i=0
    while [ "$i" -lt "$n" ]; do
      verb=$(jq -r ".[$i][0] // \"\"" "$req")
      num=$(jq -r ".[$i][1] // \"\"" "$req")
      f="$here/../.$verb-$num"
      if [ -f "$f" ]; then
        said=$(cat "$f")
      else
        case "$verb" in
          plan-show) said='{"api":1,"ok":true,"verb":"plan-show","planning":null}' ;;
          history-show) said='{"api":1,"ok":true,"verb":"history-show","rows":[]}' ;;
          approval-current) said='{"api":1,"ok":true,"verb":"approval-current","current":null}' ;;
          park-show) said='{"api":1,"ok":true,"verb":"park-show","park":null}' ;;
          question-known) said='{"api":1,"ok":true,"verb":"question-known","known":true}' ;;
          *) said='{"api":1,"ok":true,"verb":"'"$verb"'"}' ;;
        esac
      fi
      acc=$(printf '%s' "$acc" | jq -c --arg out "$said" '. + [{rc: 0, out: $out}]')
      i=$((i + 1))
    done
    rm -f "$req"
    printf '{"api":1,"ok":true,"verb":"batch","answers":%s}' "$acc" >"$out"
    answer 0 ;;
  # The open planning sessions a case wrote beside the programs, or none.
  $(sed -n 1p "$here/../store-words")*) if [ -f "$here/../.sessions" ]; then cat "$here/../.sessions" >"$out"
    else printf '%s' '{"api":1,"ok":true,"verb":"plan-show","sessions":[]}' >"$out"; fi ;;
  cycle-show*) printf '%s' '{"api":1,"ok":true,"verb":"cycle-show","cycles":[]}' >"$out" ;;
  $(sed -n 2p "$here/../store-words")*) printf '%s' '{"api":1,"ok":true,"verb":"history-show","rows":[]}' >"$out" ;;
  $(sed -n 3p "$here/../store-words")*) printf '%s' '{"api":1,"ok":true,"verb":"park-show","parks":[]}' >"$out" ;;
  approval-current*) printf '%s' '{"api":1,"ok":true,"verb":"approval-current","current":null}' >"$out" ;;
  # The approvals of `tehas start` a case wrote beside the programs, or none.
  approval-hosts*) if [ -f "$here/../.approval-hosts" ]; then cat "$here/../.approval-hosts" >"$out"
    else printf '%s' '{"api":1,"ok":true,"verb":"approval-hosts","waiting":[]}' >"$out"; fi ;;
  # The issues that had a start a case wrote beside the programs, or none.
  cycles-started*) if [ -f "$here/../.cycles-started" ]; then cat "$here/../.cycles-started" >"$out"
    else printf '%s' '{"api":1,"ok":true,"verb":"cycles-started","issues":[]}' >"$out"; fi ;;
  # The answer of any other verb is the one line of its own: a store of this
  # host has nothing to say. The leading dot is spelled out so that the body
  # file `tehas_core::testing` leaves beside the program cannot answer for a
  # read of one issue, whose name begins the same way.
  .store*.body | *.body) printf '{}' >"$out" ;;
  *) printf '%s' "{\"api\":1,\"ok\":true,\"verb\":\"$1\"}" >"$out" ;;
esac"#,
        );
        stub(&dir.join("bin"), "store", &store_body);
        dir
    }

    /// A stub program of `name` in `bin`. It records the arguments it is given
    /// and then runs `body`, which reads them from `$line` and writes its answer
    /// to a file of its own that only `answer` reads. The poll runs its calls
    /// side by side, so nothing of a call is shared: `mktemp` gives the arguments
    /// and the answer each a path of their own, no call waits for another --
    /// which is the point of the batching this file is about -- and no call
    /// reads what another left behind. `RECORD_SEP` separates the calls in the
    /// record, held in a name so that neither this program nor its reader spells
    /// an escape.
    fn stub(bin: &Path, name: &str, body: &str) {
        let mut lines: Vec<String> = [
            "#!/bin/sh".to_string(),
            format!("here='{}'", bin.display()),
            "args=$(mktemp \"$here/{name}-args.XXXXXX\")".to_string(),
            "out=$(mktemp \"$here/{name}-out.XXXXXX\")".to_string(),
            // The running list of answers the stub of the store builds, one
            // element per call of the batch's request. The request of a run of
            // the batch is read here, where the poll's standard input is still
            // open: it answers the calls below and is recorded beside the verb,
            // so a case sees what each run asked.
            "acc=[]".to_string(),
            // The record of the call is the whole call as it was asked. `batch`
            // carries its request on standard input, as the store reads it, and
            // the request is recorded beside the verb: a case counts the runs of
            // the batch and sees the calls each one asked.
            format!(
                "printf '%s{sep}' \"$*\" >>\"$here/{name}-calls\"; printf '%s' \"$*\" >\"$args\"",
                sep = RECORD_SEP,
            ),
            "line=$(cat \"$args\")".to_string(),
            "rm -f \"$args\"".to_string(),
            // The body writes `$out` and leaves through `answer`, which prints
            // it and exits with the status it is given: 0 for an answer, 1 for
            // a read that must look refused. A body that finds nothing writes
            // `{}` and answers that.
            "answer() {".to_string(),
            "  cat \"$out\"".to_string(),
            "  rm -f \"$out\"".to_string(),
            "  exit \"${1:-0}\"".to_string(),
            "}".to_string(),
        ]
        .to_vec();
        lines.extend(body.lines().map(str::to_string));
        lines.push("answer 0".to_string());
        // A call is one record: the arguments, and for `batch` the request the
        // poll wrote on its standard input, which the body reads. They are joined
        // with the separator that keeps a record of its own, so `calls_of` reads
        // one entry a call and sees the request beside the verb that asked it.
        let script = lines
            .join("\n")
            .replace("{name}", name)
            .replace("{sep}", RECORD_SEP)
            .replace("{req}", REQUEST_SEP)
            .replace("{rust}", RUST_SEP)
            + "\n";
        tehas_core::testing::write_exe(bin.join(name), script).unwrap();
    }

    /// The blocked world widened to `count` issues from #21, each on the
    /// queue, labelled blocked and held by #11: enough of them to fill more
    /// than one chunk of the comment read. The world and its queue.
    fn wide_world(count: u64) -> (Value, World) {
        let mut w = world();
        let comment = w["comments"]["21"].clone();
        let numbers: Vec<u64> = (21..21 + count).collect();
        w["blocked"] = numbers
            .iter()
            .map(|n| json!({"number": n, "labels": [{"name": crate::decide::BLOCKED}]}))
            .collect();
        w["comments"] = numbers
            .iter()
            .map(|n| (n.to_string(), comment.clone()))
            .collect::<serde_json::Map<String, Value>>()
            .into();
        (w, blocked_of(&numbers))
    }

    /// A world whose blocked issues all could start: every blocker is closed.
    fn startable(mut w: Value) -> Value {
        // The markers are an allowed account's, so the rule trusts them.
        for (_, c) in w["comments"].as_object_mut().into_iter().flatten() {
            c["data"]["repository"]["issue"]["comments"]["nodes"][0]["author"]["login"] =
                json!("alice");
        }
        w["account-ids"] = json!("alice 510\n");
        w["states"] = json!({"11": "CLOSED", "12": "CLOSED", "13": "CLOSED"});
        w
    }

    /// A snapshot given the room of a quiet host, as the fixtures' world has it:
    /// a slice with nothing in it and disk to spare, so what the rules decide
    /// rests on the issues alone.
    fn roomy(mut snap: Value) -> Value {
        const GIB: u64 = 1_073_741_824;
        snap["slice"] = json!({
            "show": {"FragmentPath": "/etc/systemd/system/tehas.slice", "ActiveState": "active",
                     "MemoryMax": (20 * GIB).to_string()},
            "docker": "systemd 2",
            "controllers": "cpuset cpu io memory hugetlb pids rdma misc",
            "cpus": "8",
            "root": "/sys/fs/cgroup",
            "scopes": {},
            "pressure": "some avg10=0.00 avg60=0.00 avg300=0.00 total=0\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=0",
        });
        snap["disk_kb"] = json!(40 * 1_048_576u64);
        snap
    }

    /// The calls the stub of `name` recorded, in the order it wrote them.
    fn calls_of(dir: &Path, name: &str) -> Vec<String> {
        std::fs::read_to_string(dir.join("bin").join(format!("{name}-calls")))
            .unwrap_or_default()
            .split(RECORD_SEP)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect()
    }

    /// The runs of `store batch` the poll asked, as one call per run: the verb,
    /// the separator of the request, and the request itself. A `park-show` of the
    /// lists owed a run of its own is not a run of the batch.
    fn batch_runs(store: &[String]) -> Vec<String> {
        // The record of a run of the batch holds the verb, the separator, and the
        // request: `batch [..]` is the call, and its request is what a case reads.
        store
            .iter()
            .filter(|c| c.contains(REQUEST_SEP))
            .cloned()
            .collect()
    }

    /// The calls the runs of `store batch` asked, as one list: each element a
    /// `[verb, argument]` pair, in the order the store was asked for them.
    fn batched_calls(store: &[String]) -> Vec<Vec<String>> {
        batch_runs(store)
            .iter()
            .flat_map(|c| {
                // `batch«tehas-request»[..]park-show --automatic`: the request is
                // the JSON array between the separator and the verb of the call
                // whose record follows it.
                let after_verb = c.split_once(REQUEST_SEP).map_or("", |(_, r)| r);
                let request = after_verb
                    .split_once(RUST_SEP)
                    .map_or(after_verb, |(r, _)| r);
                let Ok(Value::Array(calls)) = serde_json::from_str(request) else {
                    return Vec::new();
                };
                calls
                    .into_iter()
                    .filter_map(|c| {
                        let pair = c.as_array()?.clone();
                        (pair.len() == 2).then(|| {
                            pair.iter()
                                .map(|a| a.as_str().unwrap_or("").to_string())
                                .collect()
                        })
                    })
                    .collect()
            })
            .collect()
    }

    /// The whole poll of a world: the snapshot, the calls the stubs recorded,
    /// and what it asked the store. The host lives only as long as this call,
    /// so a case cannot leave it behind. The clock of
    /// `run.rs` is held for the whole of it: the poll's reads are measured against
    /// that clock, and a retry case of `run.rs` that set it while one of them ran
    /// would be the reason the read gave up.
    fn poll(world: &Value, broken: &[u64]) -> (Value, Vec<String>, Vec<String>) {
        poll_with(world, broken, &settings())
    }

    /// `poll`, under settings of the case's own.
    fn poll_with(world: &Value, broken: &[u64], c: &Settings) -> (Value, Vec<String>, Vec<String>) {
        poll_q(&blocked(), world, broken, c)
    }

    /// `poll`, with the queue as the ports' fake holds it: the open work,
    /// the closed running issues, the marks, the types and the open pull
    /// requests all come from `queue`.
    fn poll_q(
        queue: &World,
        world: &Value,
        broken: &[u64],
        c: &Settings,
    ) -> (Value, Vec<String>, Vec<String>) {
        let (snap, gh_calls, store, _) = poll_h_asked(queue, world, broken, c, true);
        (snap, gh_calls, store)
    }

    /// `poll_q`, and without the code host handle at all when `pulls` is
    /// false: a wiring that made none, where the open pull requests are
    /// nothing known rather than none open. The fourth part is the numbers
    /// of each read of the blockers' states.
    fn poll_h_asked(
        queue: &World,
        world: &Value,
        broken: &[u64],
        c: &Settings,
        pulls: bool,
    ) -> (Value, Vec<String>, Vec<String>, Vec<Vec<u64>>) {
        let _clock = crate::read::run::no_case_clock();
        let dir = host(world);
        seed(queue, &world.to_string(), broken);
        let fault = world["note-edits-fault"].as_bool().unwrap_or(false);
        let mut src = sources_of(&dir, queue, pulls, fault, None);
        let board = test_board(queue, &dir);
        let asked = std::sync::Arc::clone(&board.asked);
        src.board = Some(Box::new(board));
        let snap = match snapshot(&mut src, c) {
            Ok(s) => s,
            Err(f) => panic!("the stubs answer: {}", f.line),
        };
        let asked = asked.lock().unwrap().clone();
        (snap, calls_of(&dir, "gh"), calls_of(&dir, "store"), asked)
    }

    fn sources(dir: &Path) -> Sources<'_> {
        sources_of(dir, &blocked(), true, false, None)
    }

    /// `sources` with the queue's handles of the ports' fake: the board,
    /// the tickets and, when `pulls`, the code host, all of one world, as
    /// one wiring makes them, the marks spelt as the table spells them.
    fn sources_of<'a>(
        dir: &'a Path,
        queue: &World,
        pulls: bool,
        note_edits_fault: bool,
        guard: Option<&tehas_ports::fake::Faulty<tehas_ports::fake::FakeSite>>,
    ) -> Sources<'a> {
        use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp};
        use tehas_ports::{Actor, Caller, Scope, Site};
        let plain = FakeSite::new(queue);
        let faulty = || {
            Faulty::new(FakeSite::new(queue))
                .on(Op::Tickets(TicketsOp::NoteEdits), Fault::Unreachable)
        };
        let (by, caller) = (Actor::Ours(Scope::Full), Caller::new("test"));
        let tickets: Box<dyn tehas_ports::Tickets> = if let Some(site) = guard {
            // The port-read guard of a case: the tickets handles come from
            // the caller's `Faulty`, which keeps the list of every call, so
            // a read the rules must not make stands there in the open.
            site.tickets(&by, caller).unwrap()
        } else if note_edits_fault {
            faulty().tickets(&by, caller).unwrap()
        } else {
            plain.tickets(&by, caller).unwrap()
        };
        let blueprints: Box<dyn tehas_ports::Blueprints> = if note_edits_fault {
            faulty().blueprints(&by, caller).unwrap()
        } else {
            plain.blueprints(&by, caller).unwrap()
        };
        Sources {
            home: dir,
            calls: run::Calls {
                home: Some(dir.to_string_lossy().into_owned()),
                bound: Duration::from_secs(10),
                store_bound: Duration::from_secs(10),
                store: dir.join("bin").join("store").to_string_lossy().into_owned(),
            },
            systemctl: "true".into(),
            now: 1_793_404_800,
            models: Models {
                file: tehas_core::models::ModelFile { json: Value::Null },
                used: Vec::new(),
                provider: String::new(),
                model: String::new(),
            },
            endpoint: (String::new(), String::new()),
            code_host: pulls
                .then(|| {
                    plain
                        .code_host(&by, caller)
                        .map(|h| h as Box<dyn tehas_ports::CodeHost>)
                })
                .transpose()
                .unwrap(),
            board: Some(Box::new(test_board(queue, dir))),
            tickets: Some(tickets),
            mark_name: board::fake::label,
            marker_text: |m| tehas_ports::fake::marker_text(m),
            blueprints: Some(blueprints),
            said: Vec::new(),
            credit: None,
            faults: Vec::new(),
            titles_read: None,
        }
    }

    /// Seed the case's comments onto the queue: the same world read back
    /// through the tickets port. The texts are kept as given, and an
    /// edited comment gets the history of its case answer: the versions
    /// newest first, the last edit first below the text as created. Each
    /// poll seeds anew, so a case that widens its world between two polls
    /// reads what it holds then. `broken` names issues whose comments the
    /// site refuses.
    fn seed(queue: &World, world: &str, broken: &[u64]) {
        let world: Value = serde_json::from_str(world).unwrap();
        let _ = queue.clone().user_ids(|l| l.bytes().map(u64::from).sum());
        queue.clear_broken_comments();
        for n in broken {
            queue.fail_comments(*n);
        }
        for (k, answer) in world["comments"].as_object().into_iter().flatten() {
            let Ok(n) = k.parse::<u64>() else { continue };
            let nodes = answer["data"]["repository"]["issue"]["comments"]["nodes"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            queue.clear_comments(n);
            for node in &nodes {
                let author = node["author"]["login"].as_str().unwrap_or("");
                let body = node["body"].as_str().unwrap_or("");
                let Some(id) = queue.add_comment(n, author, body) else {
                    continue;
                };
                if node["lastEditedAt"].is_string() {
                    let mut hist = node["userContentEdits"]["nodes"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default();
                    if hist.is_empty() {
                        // A case that names an editor and no versions: the
                        // text was edited once, by them.
                        hist = vec![
                            json!({"editor": node["editor"].clone()}),
                            json!({"editor": node["author"].clone()}),
                        ];
                    }
                    // Newest first, the text as created last: the world
                    // keeps edits oldest first.
                    for v in hist.iter().rev().skip(1) {
                        let by = v["editor"]["login"].as_str().unwrap_or("nobody");
                        queue.edit_comment_elsewhere(&id, body, by);
                    }
                }
            }
        }
    }

    /// The comment nodes of one answer, for the cases' assertions.
    #[derive(Clone, Debug)]
    struct Nodes {
        items: Vec<Value>,
    }

    impl std::ops::Deref for Nodes {
        type Target = Vec<Value>;

        fn deref(&self) -> &Self::Target {
            &self.items
        }
    }

    /// The comment nodes of issue `n`'s snapshot answer.
    fn nodes_of(snap: &str, n: u64) -> Nodes {
        let snap: Value = serde_json::from_str(snap).unwrap();
        Nodes {
            items: snap["issues"][n.to_string()]["comments"]["data"]["repository"]["issue"]
                ["comments"]["nodes"]
                .as_array()
                .cloned()
                .unwrap_or_default(),
        }
    }

    /// The line of the refused read of comments, in the outcome's words.
    const FAILED_NOTES: &str = "the site failed; it may have been sent";

    #[test]
    fn a_poll_without_the_handles_of_the_queue_read_fails_closed_on_it() {
        let _clock = crate::read::run::no_case_clock();
        let dir = host(&world());
        let mut src = sources(&dir);
        src.board = None;
        let Err(f) = snapshot(&mut src, &settings()) else {
            panic!("a poll with no board handle must end on the queue read");
        };
        assert_eq!(
            f.line,
            "ERROR: the poll has no board handle to read the queue by"
        );
        let mut src = sources(&dir);
        src.tickets = None;
        let Err(f) = snapshot(&mut src, &settings()) else {
            panic!("a poll with no tickets handle must end on the queue read");
        };
        assert_eq!(
            f.line,
            "ERROR: the poll has no tickets handle to read the queue by"
        );
    }

    #[test]
    fn a_read_only_poll_whose_start_records_cannot_be_read_starts_nothing() {
        let _clock = crate::read::run::no_case_clock();
        let dir = host(&world());
        let mut c = settings();
        c.read_only = true;
        let records = Home::new(&*dir).state(State::ReadOnly);
        std::fs::write(&records, "").unwrap();
        let Err(f) = snapshot(&mut sources(&dir), &c) else {
            panic!("a poll whose start records cannot be read must end");
        };
        assert!(f.line.starts_with("ERROR: "), "{}", f.line);
        assert!(f.line.contains(State::ReadOnly.relative()), "{}", f.line);
        assert!(f.line.contains("does nothing"), "{}", f.line);
        std::fs::remove_file(&records).unwrap();
        let snap = snapshot(&mut sources(&dir), &c).unwrap_or_else(|f| panic!("{}", f.line));
        assert_eq!(snap["read_only_ran"], json!([]));
    }

    /// A queue read the site fails leaves the kind the health record names
    /// on `faults`, from core's one mapping of an answer to its line.
    #[test]
    fn a_failed_queue_read_leaves_its_kind_for_the_health_record() {
        use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp};
        use tehas_ports::{Actor, Caller, Scope, Site};
        let _clock = crate::read::run::no_case_clock();
        let dir = host(&world());
        let (by, caller) = (Actor::Ours(Scope::Full), Caller::new("test"));
        for (fault, kind) in [
            (Fault::Forbidden, "the adapter refused the call"),
            (Fault::Unreachable, "the adapter could not be reached"),
        ] {
            let mut src = sources(&dir);
            src.tickets = Some(
                Faulty::new(FakeSite::new(&blocked()))
                    .on(Op::Tickets(TicketsOp::Marks), fault)
                    .tickets(&by, caller)
                    .unwrap(),
            );
            let Err(f) = snapshot(&mut src, &settings()) else {
                panic!("a failed read of the marks must end the poll");
            };
            assert!(
                f.line
                    .starts_with("ERROR: the repository's marks of the queue could not be read"),
                "{}",
                f.line
            );
            assert_eq!(src.faults, [kind]);
        }
    }

    /// An open work too much for one read ends the poll, and its line says
    /// what a person can do: where the answer is too long and where its time
    /// is over. Any other failure says its own words alone.
    #[test]
    fn a_queue_too_large_for_one_read_says_what_to_do() {
        use tehas_ports::fake::{BoardOp, FakeSite, Fault, Faulty, Op};
        use tehas_ports::{Actor, Caller, Scope, Site};
        let _clock = crate::read::run::no_case_clock();
        let dir = host(&world());
        let (by, caller) = (Actor::Ours(Scope::Full), Caller::new("test"));
        let read = "ERROR: the open work of the queue could not be read: ";
        for (fault, line, kind) in [
            (
                Fault::Cut,
                "the answer is longer than its bound: the open issues with a label of tehas are too much for one read, close the ones that are done with",
                "the adapter's answer could not be read",
            ),
            (
                Fault::Timeout,
                "timed out before sending; where this comes at every poll, the site is slow, or the open issues with a label of tehas are too many for the time of one read: close the ones that are done with",
                "the adapter did not answer in time",
            ),
            (
                Fault::Unreachable,
                "the site could not be reached",
                "the adapter could not be reached",
            ),
        ] {
            let mut src = sources(&dir);
            src.board = Some(
                Faulty::new(FakeSite::new(&blocked()))
                    .on(Op::Board(BoardOp::OpenWork), fault)
                    .board(&by, caller)
                    .unwrap(),
            );
            let Err(f) = snapshot(&mut src, &settings()) else {
                panic!("an open work that is not read must end the poll");
            };
            assert_eq!(f.line, format!("{read}{line}"));
            assert_eq!(src.faults, [kind]);
        }
        let long = tehas_adapter_api::caller::TooLong {
            bytes: (17 << 20) + 1,
            most: 16 << 20,
        };
        let cut = Outcome::Unread(tehas_ports::Unread::Cut);
        let said = unread_queue(&cut, Some(long));
        assert!(
            said.starts_with(" (18 MiB, the bound is 16 MiB): "),
            "{said}"
        );
    }

    /// The states of the blockers a case expects, as `Issue::blockers` holds
    /// them.
    fn states(want: &[(u64, &str)]) -> BTreeMap<u64, String> {
        want.iter().map(|(n, s)| (*n, (*s).to_string())).collect()
    }

    fn settings() -> Settings {
        Settings::parse(&json!({
            "TEHAS_REPO": "acme/widget",
            "TEHAS_BOT_LOGIN": "tehas-bot",
            "TEHAS_ALLOWED_LABELERS": "alice",
        }))
    }

    /// Who credits each approval of `snap`, as a poll judges its events.
    fn credited(snap: &str) -> tehas_core::credit::Credits {
        let c = settings();
        let who = crate::case_credits::Who {
            allowed: &c.allowed,
            bot: &c.bot_login,
            millwright: &c.millwright,
        };
        crate::case_credits::of_snapshot(snap, &who, &Default::default())
    }

    /// Two blocked issues that share a blocker read their comments through
    /// the tickets port and their blockers once: the poll asks the gh stub
    /// nothing at all, one call answers the states of every blocker the
    /// queue names, and each issue is given only the numbers its own
    /// comment names (#1161).
    ///
    /// The contract is asserted against the shape of the calls and against
    /// `Snapshot::parse`, the type the rules actually read: a read that went
    /// back to a gh process per issue, a call for a number no rule asked
    /// about, or an answer whose shape `parse` cannot type, all fail here.
    #[test]
    fn the_blocked_issues_read_their_comments_side_by_side_and_their_blockers_once() {
        let w = world();
        let (snap, calls, store, blocker_reads) =
            poll_h_asked(&blocked(), &w, &[], &settings(), true);

        // The poll asks the gh stub nothing: the notes, the events and the
        // blockers all come through the ports.
        assert!(calls.is_empty(), "the poll makes no gh call: {calls:?}");
        // The states of every blocker are one read of the board. #23 names
        // #13, which no other issue names, so a read of the same list one
        // issue at a time costs three reads here, not one.
        assert_eq!(
            blocker_reads,
            [vec![11, 12, 13]],
            "the states of the blockers are one read of each blocker once"
        );

        // Each issue holds its own numbers, from that one answer, and the shape
        // is what the reader's types say it is.
        let parsed = Snapshot::parse(&snap);
        assert_eq!(parsed.issues[&21].blockers, states(&[(11, "OPEN")]));
        assert_eq!(
            parsed.issues[&22].blockers,
            states(&[(11, "OPEN"), (12, "CLOSED")])
        );
        assert_eq!(parsed.issues[&23].blockers, states(&[(13, "OPEN")]));
        for n in 21..=23 {
            assert!(
                parsed.issues[&n].comments.is_some(),
                "issue {n} has the comments the poll read"
            );
            let nodes = nodes_of(&snap.to_string(), n);
            assert_eq!(nodes.len(), 1, "issue {n} keeps its own comment");
            assert_eq!(
                nodes[0]["body"],
                w["comments"][n.to_string()]["data"]["repository"]["issue"]["comments"]["nodes"][0]
                    ["body"],
                "issue {n} keeps its own comment"
            );
            assert_eq!(nodes[0]["author"]["login"], "tehas-bot");
            assert!(nodes[0].get("userContentEdits").is_none(), "{nodes:?}");
        }
        // The store is still asked once for the per-issue reads of the three
        // issues: batching the two reads of rule 6 did not turn one run of
        // `store batch` into three, and every park and approval of the list is
        // asked in one of its requests rather than by a call of its own.
        let runs = batch_runs(&store);
        let asked = batched_calls(&store);
        for n in 21..=23 {
            assert!(
                asked
                    .iter()
                    .any(|c| c == &["park-show".to_string(), n.to_string()]),
                "issue {n}'s park is asked in a run of the batch: {store:?}"
            );
            assert!(
                asked
                    .iter()
                    .any(|c| c == &["approval-current".to_string(), n.to_string()]),
                "issue {n}'s approval is asked in a run of the batch: {store:?}"
            );
        }
        // The three issues are two reads apiece: the runs that asked them are
        // fewer than the calls, so the list went in batches and not one apiece.
        assert!(
            runs.len() < asked.len(),
            "{} runs of the store answered the {asked:?} of the batch",
            runs.len()
        );
    }

    /// With TEHAS_ISSUE_TYPES mapping improvement, the queue asks the owner's
    /// types and an issue of the type carries `tehas:improvement` in every
    /// read the rules take of it, with no read of its events by name.
    /// Without the setting the queue asks neither: no ticket read is paid for
    /// a type no rule maps.
    #[test]
    fn an_issue_of_the_improvement_type_carries_the_label_and_costs_no_read() {
        let w = world();
        let typed = blocked()
            .kind(tehas_ports::Kind::Task)
            .kind(tehas_ports::Kind::named("Improvement"))
            .ticket(40, |t| {
                t.title("issue 40")
                    .mark(tehas_ports::Mark::Choice(tehas_ports::Choice::Lean))
                    .kind(tehas_ports::Kind::named("Improvement"))
            })
            .ticket(41, |t| {
                t.title("issue 41")
                    .mark(tehas_ports::Mark::Choice(tehas_ports::Choice::Lean))
                    .kind(tehas_ports::Kind::Task)
            });
        let mut c = settings();
        c.improvement_type = Some("Improvement".into());
        let (snap, calls, _) = poll_q(&typed, &w, &[], &c);
        // The fake's types beside the two the world names.
        let types = snap["issue_types"].as_array().unwrap();
        assert!(
            types.contains(&json!("Task")) && types.contains(&json!("Improvement")),
            "{types:?}"
        );
        let lean = json!([{"name": crate::decide::LEAN}]);
        let improvement =
            json!([{"name": crate::decide::LEAN}, {"name": crate::decide::IMPROVEMENT}]);
        assert_eq!(snap["issues"]["40"]["work"]["labels"], improvement);
        assert_eq!(snap["issues"]["40"]["view"]["labels"], improvement);
        assert_eq!(snap["issues"]["41"]["work"]["labels"], lean);
        assert!(!calls.iter().any(|c| c.contains("issues/40/events")));

        let (snap, _, _) = poll_q(&typed, &w, &[], &settings());
        assert_eq!(snap["issues"]["40"]["work"]["labels"], lean);
        assert!(snap.get("issue_types").is_none());
    }

    /// A poll reads whole the issues that carry a mark of the factory, and of
    /// the others only those one of them or the host's records name (#6108).
    #[test]
    fn the_queue_is_the_marked_issues_and_the_ones_they_name() {
        use tehas_ports::{Act, CloseReason, Mark, TicketKey};
        let key = |n: u64| TicketKey::Number(n.try_into().unwrap());
        let ready = Mark::Act(Act::Approve);
        let many = (100..1100).fold(blocked_of(&[21]), |w, n| w.ticket(n, |t| t));
        let queue = many
            .ticket(30, |t| t.mark(ready.clone()))
            .ticket(31, |t| t.title("Billing").part(key(30)))
            .ticket(32, |t| t.mark(ready.clone()))
            .ticket(33, |t| t.closed(CloseReason::Done).part(key(32)))
            .ticket(34, |t| t.mark(Mark::Epic));
        let (snap, _, _) = poll_q(&queue, &world(), &[], &settings());
        let read = |n: u64| !snap["issues"][n.to_string()]["work"].is_null();
        assert!(read(21) && read(30) && read(32), "the marked ones");
        assert_eq!(
            snap["issues"]["31"]["work"]["parts"],
            json!([30]),
            "the epic of #30, which carries no mark"
        );
        assert!(!read(33), "a closed epic is no open work");
        assert!(!read(34), "the epic mark asks for nothing");
        assert!((100..1100).all(|n| !read(n)), "the thousand others");
    }

    /// An epic that carries no mark and could not be read is unread and not
    /// missing, so what rests on its approval waits. An issue that `tehas
    /// start` approved and that is gone is none of the queue's.
    #[test]
    fn an_issue_named_by_the_queue_is_unread_or_not_there() {
        use tehas_ports::fake::{BoardOp, FakeSite, Fault, Faulty, Op};
        use tehas_ports::{Act, Actor, Caller, Mark, Scope, Site, TicketKey};
        let _clock = crate::read::run::no_case_clock();
        let queue = blocked_of(&[21])
            .ticket(30, |t| t.mark(Mark::Act(Act::Approve)))
            .ticket(31, |t| t.part(TicketKey::Number(30.try_into().unwrap())));
        for refused in [true, false] {
            let dir = host(&world());
            let gone =
                json!({"api": 1, "ok": true, "verb": "approval-hosts", "waiting": [{"issue": 99}]});
            fixture(&dir, "approval-hosts", &gone);
            let mut src = sources_of(&dir, &queue, true, false, None);
            let mut site = Faulty::new(FakeSite::new(&queue));
            if refused {
                site = site.on(Op::Board(BoardOp::WorkItems), Fault::Forbidden);
            }
            let caller = Caller::new("test");
            src.board = Some(site.board(&Actor::Ours(Scope::Full), caller).unwrap());
            let snap = match snapshot(&mut src, &settings()) {
                Ok(s) => s,
                Err(f) => panic!("the poll goes on: {}", f.line),
            };
            assert!(!snap["issues"]["30"]["work"].is_null(), "{refused}");
            let unread = &snap["unread"];
            assert_eq!(!unread["31"].is_null(), refused, "{unread}");
            assert_eq!(!unread["99"].is_null(), refused, "{unread}");
        }
    }

    /// A refused finish took its label off, so the report of the last poll is
    /// what names the issue. A paused poll labels nothing and reads no titles.
    #[test]
    fn a_finish_in_doubt_is_read_and_a_paused_poll_leaves_the_titles() {
        let queue = blocked_of(&[21])
            .ticket(35, |t| t)
            .ticket(36, |t| t.title("EPIC: Billing"));
        for paused in [false, true] {
            let _clock = crate::read::run::no_case_clock();
            let dir = host(&world());
            let mut src = sources_of(&dir, &queue, true, false, None);
            let home = tehas_core::home::Home::new(src.home);
            let clear = format!("Do it{}", crate::finish::ASK_AGAIN);
            let held = json!({"issue": 35, "why": tehas_core::hold::HELD_ACCOUNT,
                "text": "It does not count", "clear": clear});
            let report = home.live(tehas_core::home::Live::Dispatch);
            std::fs::create_dir_all(report.parent().unwrap()).unwrap();
            std::fs::write(report, json!({"held": [held]}).to_string()).unwrap();
            if paused {
                let flag = home.state(tehas_core::home::State::Pause);
                std::fs::create_dir_all(flag.parent().unwrap()).unwrap();
                std::fs::write(
                    flag,
                    r#"{"by":"a","at":"2026-10-02T00:00:00Z","reason":"r"}"#,
                )
                .unwrap();
            }
            let snap = match snapshot(&mut src, &settings()) {
                Ok(s) => s,
                Err(f) => panic!("the poll goes on: {}", f.line),
            };
            assert_eq!(snap["finish_doubts"][0]["issue"], json!(35), "{paused}");
            assert_eq!(src.titles_read.is_none(), paused);
            assert_eq!(
                snap["epic_titled"],
                if paused { json!([]) } else { json!([36]) }
            );
        }
    }

    /// An open issue titled with the epic marker that lacks `epic` is listed for
    /// the label. Its events are read whole when the page holds none of the
    /// label, so a removal the page cut off is still seen; one the page does
    /// show, and an issue that carries the label, cost no read.
    #[test]
    fn an_epic_titled_issue_is_listed_and_its_events_read_whole_when_the_page_shows_none() {
        use tehas_ports::{At, Happened, Mark};
        let w = world();
        let at = Some(At::new(
            tehas_core::time::from_iso("2026-10-02T00:00:00Z").unwrap(),
        ));
        let epic = "EPIC: Billing rework";
        let epics = blocked()
            .ticket(30, |t| t.title(epic))
            .ticket(31, |t| {
                t.title(epic)
                    .event(Happened::Unmarked(Mark::Epic), Some("alice"), at)
            })
            .ticket(32, |t| t.title(epic).marked(Mark::Epic, "alice"))
            .ticket(33, |t| t.title("feat: a part of epic 30"));
        let (snap, calls, _) = poll_q(&epics, &w, &[], &settings());
        assert_eq!(snap["epic_titled"], json!([30, 31]));
        // #30's events are read through the tickets port, as the credit
        // judge's read of it is: the page's REST read beside it is gone, so
        // no issue of the page pays a read by name. Its history is empty,
        // and the rules read it empty rather than a failed REST answer.
        for n in 30..=33 {
            let read = calls
                .iter()
                .filter(|c| c.contains(&format!("issues/{n}/events?")))
                .count();
            assert_eq!(read, 0, "#{n}: {calls:?}");
        }
        assert_eq!(snap["issues"]["30"]["events"], json!([]));
    }

    /// An issue whose page timeline disagrees with its labels is read whole
    /// once, through the tickets port: the REST events read beside the page
    /// is not made at all, and what the rules read is the history the port
    /// gave - the same read the credit judge judges, one owner in `credit`.
    #[test]
    fn a_cut_page_issue_is_answered_from_the_port_history_once() {
        use tehas_ports::{Act, At, Happened, Mark};
        let at = Some(At::new(
            tehas_core::time::from_iso("2026-10-01T00:00:00Z").unwrap(),
        ));
        // #30 carries the blocked label with no event of it on the page, so
        // the guard reads it whole; its one event is the epic mark's.
        let epics = blocked().ticket(30, |t| {
            t.title("issue 30")
                .text("a body")
                .author("alice")
                .mark(Mark::Act(Act::Block))
                .mark(Mark::Epic)
                .event(Happened::Marked(Mark::Epic), Some("bob"), at)
        });
        let w = world();
        let (snap, calls, _) = poll_q(&epics, &w, &[], &settings());
        let read = calls
            .iter()
            .filter(|c| c.contains("issues/30/events?"))
            .count();
        assert_eq!(read, 0, "no REST events read by name: {calls:?}");
        let ev = &snap["issues"]["30"]["events"];
        assert_eq!(ev.as_array().map(Vec::len), Some(1), "{ev}");
        assert_eq!(ev[0]["event"], json!("labeled"));
        assert_eq!(ev[0]["label"]["name"], json!("epic"));
        assert_eq!(ev[0]["actor"]["login"], json!("bob"));
        assert_eq!(ev[0]["created_at"], json!("2026-10-01T00:00:00Z"));
    }

    /// A ready issue whose newest application on the page is no newer than
    /// the approval its last start used is read whole again: the page holds
    /// only the newest retitle, and the read of the tickets history holds
    /// them all, which is what the rules see. An issue whose page shows a
    /// newer application costs no such read.
    #[test]
    fn a_ready_label_no_newer_than_the_last_start_reads_the_events_whole() {
        use tehas_ports::{Act, At, Happened, Mark};
        let mut w = world();
        let ready = Mark::Act(Act::Approve);
        let at = |iso: &str| Some(At::new(tehas_core::time::from_iso(iso).unwrap()));
        let retitle = |from: &str, to: &str| Happened::Retitled {
            from: from.to_string(),
            to: to.to_string(),
        };
        // #50 shows its one application of the ready label, stamped with the
        // approval its last start used, and its page cut leaves the earlier
        // retitle out. #51 shows a newer application and is left alone.
        let ready_world = blocked()
            .ticket(50, |t| {
                t.title("issue 50")
                    .text("Words.")
                    .mark(ready.clone())
                    .event(
                        Happened::Marked(ready.clone()),
                        Some("alice"),
                        at("2026-10-02T22:13:03Z"),
                    )
                    .event(
                        retitle("issue 50", "issue 50 again"),
                        Some("alice"),
                        at("2026-10-03T03:00:07Z"),
                    )
                    .event(
                        retitle("issue 50 again", "issue 50 once more"),
                        Some("alice"),
                        at("2026-10-03T12:26:07Z"),
                    )
            })
            .ticket(51, |t| {
                t.title("issue 51")
                    .text("Words.")
                    .mark(ready.clone())
                    // Two early retritles of its own, by a name no other
                    // issue carries: its answer below can then only be its
                    // own page's one read of its history, since the guard
                    // beside refuses any further read of it, and the names
                    // tell one issue's answer from another's.
                    .event(
                        retitle("issue 51", "issue 51 first"),
                        Some("bob"),
                        at("2026-10-01T00:00:00Z"),
                    )
                    .event(
                        retitle("issue 51 first", "issue 51"),
                        Some("bob"),
                        at("2026-10-01T00:00:01Z"),
                    )
                    .event(
                        Happened::Marked(ready.clone()),
                        Some("alice"),
                        at("2026-10-02T22:13:03Z"),
                    )
                    .event(
                        Happened::Unmarked(ready.clone()),
                        Some("tehas-bot"),
                        at("2026-10-03T02:30:05Z"),
                    )
                    .event(
                        Happened::Marked(ready.clone()),
                        Some("alice"),
                        at("2026-10-03T12:26:07Z"),
                    )
            });
        let sum = tehas_core::approval::body_sha256(&json!({"body": "Words."}));
        let used = tehas_core::time::from_iso("2026-10-02T22:13:03Z").unwrap();
        let said = format!(
            "{{\"api\":1,\"ok\":true,\"verb\":\"approval-current\",\"approval\":null,\"current\":{{\"at\":{used},\"by\":\"alice\",\"how\":\"approved\",\"body_sha256\":\"{sum}\",\"input\":{{}}}},\"rests_on\":null}}"
        );
        w["approvals"] = json!({"50": said, "51": said});
        // The guard of the case is the port itself: the tickets handles
        // come from a `Faulty` whose list of calls the test reads after
        // the poll, so every history read of every issue stands there in
        // the open. The behind issue owes two reads, its page read and the
        // whole read that replaces its answer; the left-alone issue owes
        // its page read alone, and a whole read beside it would show as a
        // second call of its name.
        let _clock = crate::read::run::no_case_clock();
        let dir = host(&w);
        seed(&ready_world, &w.to_string(), &[]);
        let guard = tehas_ports::fake::Faulty::new(tehas_ports::fake::FakeSite::new(&ready_world));
        let mut src = sources_of(&dir, &ready_world, true, false, Some(&guard));
        let board = test_board(&ready_world, &dir);
        src.board = Some(Box::new(board));
        let snap = match snapshot(&mut src, &settings()) {
            Ok(s) => s,
            Err(f) => panic!("the stubs answer: {}", f.line),
        };
        let calls = calls_of(&dir, "gh");
        assert!(
            calls.is_empty(),
            "the whole read comes from the ports: {calls:?}"
        );
        let reads = |n: u64| -> usize {
            let key = tehas_ports::Item::Ticket(tehas_ports::TicketKey::Number(
                std::num::NonZeroU64::new(n).expect("a number"),
            ));
            guard
                .asked()
                .iter()
                .filter(|c| {
                    c.op == tehas_ports::fake::Op::Tickets(tehas_ports::fake::TicketsOp::History)
                        && c.item.as_ref() == Some(&key)
                })
                .count()
        };
        assert_eq!(
            reads(50),
            1,
            "the behind issue pays the one history read that answers it whole"
        );
        assert_eq!(
            reads(51),
            1,
            "the left-alone issue pays its page read alone, no whole read beside it"
        );
        let renamed_by = |n: u64| -> Vec<String> {
            snap["issues"][n.to_string()]["events"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter(|e| e["event"] == "renamed")
                        .map(|e| e["actor"]["login"].as_str().unwrap_or("?"))
                        .map(|name| tehas_core::events::claimed(name).to_string())
                        .collect()
                })
                .unwrap_or_else(|| vec!["refused".to_string()])
        };
        // Two renamed events of alice are the whole read of #50's own
        // history replacing the page. #51 is left on its page, answering
        // its own two retritles under bob: a wrong whole read of it would
        // answer refused, and no answer of one issue can pass for the
        // other's.
        assert_eq!(
            renamed_by(50),
            vec!["alice", "alice"],
            "the behind issue is read whole again, of its own history"
        );
        assert_eq!(
            renamed_by(51),
            vec!["bob", "bob"],
            "the kept page costs no whole read: its own retritles stand, named as its own"
        );
        assert_eq!(
            snap["issues"]["50"]["approval"]["at"],
            json!("2026-10-02T22:13:03Z")
        );
    }

    /// The refreshing sweep reads the events of its pull requests: the code
    /// host answers one read of each change (#1423), and each pull request
    /// keeps its own answer. A pull request with no event of the mark on
    /// record reads an empty history, not a failed one.
    #[test]
    fn the_refreshing_sweep_reads_the_events_of_its_pull_requests() {
        use tehas_ports::{ChangeHappened, Mark, State};
        let refresh = Mark::State(State::Refreshing);
        // Each pull request is marked by a name of its own, so one pull
        // request's answer can never pass for another's: a mispairing leaves
        // an answer whose actor is not the one this change's event gave.
        let queue = blocked()
            .change(31, "refresh-31", |c| {
                c.mark(refresh.clone())
                    .event("tehas-bot-31", ChangeHappened::Marked(refresh.clone()))
            })
            .change(32, "refresh-32", |c| {
                c.mark(refresh.clone())
                    .event("tehas-bot-32", ChangeHappened::Marked(refresh.clone()))
            })
            .change(33, "refresh-33", |c| {
                c.mark(refresh.clone())
                    .event("tehas-bot-33", ChangeHappened::Marked(refresh.clone()))
            })
            .change(34, "refresh-34", |c| c.mark(refresh.clone()));
        // A waiting request is what has the list read.
        let w = world();
        let _clock = crate::read::run::no_case_clock();
        let dir = host(&w);
        std::fs::write(Home::new(&*dir).refresh_request(40), r#"{"asked":"pr"}"#).unwrap();
        let mut src = sources_of(&dir, &queue, true, false, None);
        let snap = match snapshot(&mut src, &settings()) {
            Ok(s) => s,
            Err(f) => panic!("the stubs answer: {}", f.line),
        };
        let said = |n: u64| {
            json!([{"event": "labeled", "label": {"name": "tehas:refreshing"},
                    "actor": {"login": format!("tehas-bot-{n}")},
                    "created_at": "2026-10-02T00:00:00Z"}])
        };
        for n in 31..=33u64 {
            assert_eq!(
                snap["issues"][n.to_string()]["events"],
                said(n),
                "pull request {n} keeps its own events"
            );
        }
        assert_eq!(
            snap["issues"]["34"]["events"],
            json!([]),
            "a pull request with no event of the mark reads empty"
        );
        let calls = calls_of(&dir, "gh");
        assert!(
            calls.is_empty(),
            "the sweep asks the gh stub nothing: {calls:?}"
        );
    }

    /// An issue's records after the writers of a poll.
    #[test]
    fn the_three_records_agree_after_the_writers_of_a_poll() {
        use tehas_ports::fake::FakeSite;
        use tehas_ports::{Actor, Caller, Depth, MarkerEdit, Scope, Site};
        let _clock = crate::read::run::no_case_clock();
        let (queue, w) = (blocked(), world());
        seed(&queue, &w.to_string(), &[]);
        let site = FakeSite::new(&queue);
        let by = Actor::Ours(Scope::Full);
        let mut writes = site.blueprint_writes(&by, Caller::new("test")).unwrap();
        let no = BlueprintNo::new(21).unwrap();
        let now = writes.blueprint(no, Depth::Cut { notes: 0 }).unwrap();
        writes
            .edit(
                no,
                None,
                Some("edited"),
                &MarkerEdit::default(),
                &now.revision,
            )
            .unwrap();
        let dir = host(&w);
        let home = Home::new(&*dir);
        for n in [21, 40] {
            std::fs::write(home.refresh_request(n), r#"{"at":"x"}"#).unwrap();
        }
        std::fs::create_dir_all(home.plan_starts()).unwrap();
        let start = host::plan_start_file(&dir, 21);
        std::fs::write(start, r#"{"by":"alice","sum":"21"}"#).unwrap();
        let mut src = sources_of(&dir, &queue, true, false, None);
        src.board = Some(Box::new(test_board(&queue, &dir)));
        let mut snap = match snapshot(&mut src, &settings()) {
            Ok(s) => s,
            Err(f) => panic!("the stubs answer: {}", f.line),
        };
        for settled in [false, true] {
            if settled {
                let _ = crate::pins::settle(&dir, &snap);
                assert!(!fill(&src, &mut snap, &[]));
            }
            let issues = snap["issues"].as_object().unwrap();
            for (n, i) in issues {
                for k in ["body", "rawBody"] {
                    let edit = i["edit"].get(k);
                    assert_eq!(i["work"].get(k), edit, "#{n} {k}");
                    assert_eq!(i["view"].get(k), edit, "#{n} {k}");
                }
            }
            let one = &issues["21"];
            assert_eq!(one["edit"]["body"], "edited");
            assert_eq!(one["edit"]["userContentEdits"]["totalCount"], 1, "{one}");
            assert_eq!(one["plan_start"]["by"], "alice");
            assert_eq!(one["request"]["at"], "x");
            assert!(one["comments"].is_object() && one.get("park").is_some());
            assert_eq!(issues["22"]["edit"]["body"], format!("a body\n\n{SPEC}"));
        }
    }

    /// With no refresh on record, the pull requests marked tehas:refreshing
    /// are listed while a request waits, whoever wrote it, and not when none
    /// does.
    #[test]
    fn the_refreshing_list_is_read_while_a_request_waits() {
        for (body, read) in [
            (Some(r#"{"asked":"pr"}"#), true),
            (Some(r#"{"at":"x"}"#), true),
            (None, false),
        ] {
            let _clock = crate::read::run::no_case_clock();
            let w = world();
            let dir = host(&w);
            if let Some(body) = body {
                std::fs::write(Home::new(&*dir).refresh_request(40), body).unwrap();
            }
            let queue = blocked();
            let mut src = sources_of(&dir, &queue, true, false, None);
            let board = test_board(&queue, &dir);
            let asked = std::sync::Arc::clone(&board.changes);
            src.board = Some(Box::new(board));
            let s = settings();
            let snap = match snapshot(&mut src, &s) {
                Ok(s) => s,
                Err(f) => panic!("the stubs answer: {}", f.line),
            };
            let asked = asked.lock().unwrap();
            let listed = asked
                .iter()
                .any(|words| words.iter().any(|w| w == "State(Refreshing)"));
            assert_eq!(listed, read, "{body:?}: {asked:?}");
            assert_eq!(snap.get("refreshing").is_some(), read, "{body:?}");
            let waiting = if body.is_some() {
                json!([40])
            } else {
                json!([])
            };
            assert_eq!(snap["refresh_requests"], waiting);
        }
    }

    /// The record that a hold was said is read at the path and the length its
    /// writer in apply.rs uses, so a key it kept is recognised as said.
    #[test]
    fn the_said_record_is_read_where_and_as_far_as_its_writer_keeps_it() {
        let _clock = crate::read::run::no_case_clock();
        let dir = host(&world());
        std::fs::write(Home::new(&*dir).refresh_request(40), r#"{"at":"x"}"#).unwrap();
        let key = "k".repeat(SAID_MAX + 50);
        std::fs::write(said_file(&dir, 40), &key).unwrap();
        let mut src = sources(&dir);
        let snap = match snapshot(&mut src, &settings()) {
            Ok(s) => s,
            Err(f) => panic!("the stubs answer: {}", f.line),
        };
        assert_eq!(
            snap["issues"]["40"]["refresh_said"],
            json!(&key[..SAID_MAX])
        );
    }

    /// The record of a plan's start is read for the issues the rule can start,
    /// each its own, and it reaches the type the rule reads.
    #[test]
    fn a_candidate_is_given_the_record_of_its_plan_and_no_other_is() {
        // The clock of `run.rs` stands for the reads of this host, as it does for
        // every poll of these cases.
        let _clock = crate::read::run::no_case_clock();
        let dir = host(&world());
        std::fs::create_dir_all(Home::new(&*dir).plan_starts()).unwrap();
        for n in [21, 99] {
            let body = format!(r#"{{"by":"alice","sum":"{n}"}}"#);
            std::fs::write(host::plan_start_file(&dir, n), body).unwrap();
        }
        let mut src = sources(&dir);
        let snap = match snapshot(&mut src, &settings()) {
            Ok(s) => s,
            Err(f) => panic!("the stubs answer: {}", f.line),
        };
        let parsed = Snapshot::parse(&snap);
        assert_eq!(
            parsed.issues[&21].plan_start,
            Some(crate::snapshot::PlanStart::Record {
                by: "alice".into(),
                sum: Some("21".into()),
                event: None
            })
        );
        assert_eq!(parsed.issues[&22].plan_start, None);
        assert!(!parsed.issues.contains_key(&99), "no candidate, no read");
    }

    /// The last poll's two notes are read where the writer leaves them.
    #[test]
    fn the_notes_of_the_last_poll_are_read_from_their_files() {
        let _clock = crate::read::run::no_case_clock();
        let dir = host(&world());
        std::fs::write(
            Home::new(&*dir).state(State::BranchCheck),
            "main is gone\n\n",
        )
        .unwrap();
        std::fs::write(Home::new(&*dir).state(State::RefreshHeld), "no continue-pr").unwrap();
        let mut src = sources(&dir);
        let snap = match snapshot(&mut src, &settings()) {
            Ok(s) => s,
            Err(f) => panic!("the stubs answer: {}", f.line),
        };
        assert_eq!(snap["branch_note"], json!("main is gone"));
        assert_eq!(snap["refresh_held"], json!("no continue-pr"));
    }

    /// The host's approvals reach the rules only for the issues open on the
    /// queue's page: an approval of a closed issue, or of a number the page
    /// does not hold, is dropped, so nothing of it is started.
    #[test]
    fn a_host_approval_of_an_issue_not_open_is_dropped() {
        let _clock = crate::read::run::no_case_clock();
        let w = world();
        // #40 is closed and still carries the running mark: the queue names
        // it in `marked` as a closed one, and nothing else.
        let queue = blocked().ticket(40, |t| {
            t.title("issue 40")
                .mark(tehas_ports::Mark::State(tehas_ports::State::Running))
                .closed(tehas_ports::CloseReason::Done)
        });
        let dir = host(&w);
        let waiting = |n: u64| json!({"issue": n, "at": 1_793_404_000, "body_sha256": "x", "title_sha256": null});
        fixture(
            &dir,
            "approval-hosts",
            &json!({"api": 1, "ok": true, "verb": "approval-hosts",
                    "waiting": [waiting(21), waiting(40), waiting(77)]}),
        );
        let mut src = sources_of(&dir, &queue, true, false, None);
        let snap = match snapshot(&mut src, &settings()) {
            Ok(s) => s,
            Err(f) => panic!("the stubs answer: {}", f.line),
        };
        let starts: Vec<u64> = snap["host_starts"]
            .as_array()
            .unwrap_or_else(|| panic!("the approvals were read: {}", snap["host_starts"]))
            .iter()
            .filter_map(|h| h["issue"].as_u64())
            .collect();
        assert_eq!(starts, vec![21], "only the open issue's approval stands");
        let parsed = Snapshot::parse(&snap);
        let hosts: Vec<u64> = parsed
            .host_starts
            .unwrap_or_default()
            .iter()
            .filter_map(|h| h.issue)
            .collect();
        assert_eq!(hosts, vec![21]);
    }

    /// A comment that names nothing asks nothing of the blockers: the poll pays
    /// no call for a list of none, and the issue's blockers are empty rather
    /// than unreadable.
    #[test]
    fn a_blocked_issue_with_nothing_to_name_asks_nothing_of_the_blockers() {
        let mut world = world();
        // The one blocked issue of the queue, and its newest comment names no
        // blocker at all.
        let queue = blocked_of(&[21]);
        world["comments"] = json!({"21": {"data": {"repository": {"issue": {"comments":
                {"nodes": [{"body": "no marker here"}]}}}}}});
        let (snap, _, _, blocker_reads) = poll_h_asked(&queue, &world, &[], &settings(), true);
        assert!(
            blocker_reads.is_empty(),
            "no blocker is named, so none is asked: {blocker_reads:?}"
        );
        let parsed = Snapshot::parse(&snap);
        assert!(parsed.issues[&21].blockers.is_empty());
        assert!(parsed.issues[&21].comments.is_some());
        let nodes = nodes_of(&snap.to_string(), 21);
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0]["body"], "no marker here");
        assert!(nodes[0].get("userContentEdits").is_none(), "{nodes:?}");
    }

    /// Issue 21's comments: one never edited, and one of the factory's own
    /// account that `editor` edited, read while the site refuses every
    /// comment's history.
    fn edited_by(editor: &str) -> (Snapshot, Nodes) {
        let mut world = world();
        world["comments"] = json!({"21": {"data": {"repository": {"issue": {"comments":
        {"nodes": [
            {"id": "IC_kwDOplain", "body": "never edited",
             "lastEditedAt": null, "editor": null},
            {"id": "IC_kwDOedited", "body": "<!-- tehas:retry -->",
             "author": {"login": "tehas-bot"},
             "lastEditedAt": "2026-10-04T00:00:00Z",
             "editor": {"login": editor}}
        ]}}}}}});
        world["note-edits-fault"] = json!(true);
        let (snap, _, _) = poll_q(&blocked_of(&[21]), &world, &[], &settings());
        let nodes = nodes_of(&snap.to_string(), 21);
        (Snapshot::parse(&snap), nodes)
    }

    /// The rules judge a comment by its last editor and the time of that edit.
    /// Both come with the comment, so no history is asked for either comment.
    #[test]
    fn an_edited_comment_carries_its_last_editor_and_the_time() {
        let (snap, nodes) = edited_by("mallory");
        assert!(nodes[0]["lastEditedAt"].is_null() && nodes[0]["editor"].is_null());
        assert!(nodes[1]["lastEditedAt"].is_string(), "{nodes:?}");
        let read = snap.issues[&21].comments.as_ref().unwrap();
        let read = read.listed().unwrap();
        assert!(!read[0].edited);
        assert!(read[1].edited && read[1].editor_login() == "mallory");
    }

    #[test]
    fn an_edited_comment_reads_whole_while_its_history_is_refused() {
        let (snap, nodes) = edited_by("tehas-bot");
        assert!(nodes[1].get("userContentEdits").is_none(), "{nodes:?}");
        let read = snap.issues[&21].comments.as_ref().unwrap();
        let read = read.listed().unwrap();
        assert!(read[1].edited && read[1].editor_login() == "tehas-bot");
    }

    /// A comment read the site refused is a failed read for that issue, not
    /// an empty one: the snapshot holds `{"failed": true}` and the outcome's
    /// line, which `Snapshot::parse` turns into no comments at all, and
    /// decide ends the poll on it rather than reading an issue as one that
    /// names no blocker, so a hold stays a hold and the held issue starts
    /// nothing. The other issues keep their answers: the read is per issue
    /// now, and the refused read of one is no longer the failure of all.
    #[test]
    fn a_failed_comment_read_holds_its_issue_and_starts_nothing() {
        let w = startable(world());
        // With every read answered, the poll goes as far as a start.
        let (snap, _, _) = poll(&w, &[]);
        let d = crate::decide::decide(
            &Snapshot::parse(&roomy(snap.clone())),
            &settings(),
            &credited(&snap.to_string()),
            true,
        );
        assert!(
            !d.picked.is_empty(),
            "the answered world starts: {:?}",
            d.log
        );
        // #22's comments are refused; #21 and #23 stand.
        let (snap, _, _) = poll(&w, &[22]);
        let parsed = Snapshot::parse(&snap);
        assert_eq!(
            snap["issues"]["22"]["comments"],
            json!({"failed": true, "line": FAILED_NOTES}),
            "#22's read is refused"
        );
        assert!(
            parsed.issues[&22].comments.is_none(),
            "#22 has no comments to decide on"
        );
        for n in [21, 23] {
            assert!(
                parsed.issues[&n].comments.is_some(),
                "issue {n} keeps the comments of its own read"
            );
        }
        let d = crate::decide::decide(
            &Snapshot::parse(&roomy(snap.clone())),
            &settings(),
            &credited(&snap.to_string()),
            true,
        );
        assert_ne!(d.exit, 0, "the poll ends on the failed read: {:?}", d.log);
        assert!(
            !d.picked.contains(&22),
            "the held issue starts nothing: {:?}",
            d.picked
        );
        assert!(
            d.log
                .iter()
                .any(|l| l.starts_with("ERROR: unreadable comments of #22")
                    && l.ends_with(&format!(": {FAILED_NOTES}"))),
            "the poll names the read and the outcome's words: {:?}",
            d.log
        );
    }

    /// The comment read is one read of the tickets port an issue: twelve
    /// blocked issues all keep their own comment, and a read the site
    /// refused holds that issue alone and spoils none of the others'
    /// answers. A refused read still ends the whole poll: a hold the poll
    /// cannot read stays a hold, and nothing starts.
    #[test]
    fn the_comment_read_is_one_an_issue_and_a_failed_read_spoils_only_its_own() {
        let (w, q) = wide_world(12);
        let w = startable(w);
        let (snap, _, _) = poll_q(&q, &w, &[], &settings());
        for n in 21..=32 {
            let nodes = nodes_of(&snap.to_string(), n);
            assert_eq!(nodes.len(), 1, "issue {n} is read once, whole");
            assert_eq!(
                nodes[0]["body"],
                w["comments"][n.to_string()]["data"]["repository"]["issue"]["comments"]["nodes"][0]
                    ["body"],
                "issue {n} keeps its own comment"
            );
        }

        // #32 is refused; its neighbours keep their answers.
        let (snap, _, _) = poll_q(&q, &w, &[32], &settings());
        for n in 21..=31 {
            assert!(
                snap["issues"][n.to_string()]["comments"]
                    .get("failed")
                    .is_none(),
                "issue {n} keeps the answer of its own read"
            );
        }
        assert_eq!(
            snap["issues"]["32"]["comments"],
            json!({"failed": true, "line": FAILED_NOTES})
        );
        // The refused issue is held; the poll goes on and the rest start.
        let d = crate::decide::decide(
            &Snapshot::parse(&roomy(snap.clone())),
            &settings(),
            &credited(&snap.to_string()),
            true,
        );
        assert!(
            !d.picked.contains(&32),
            "the refused issue is held: {:?}",
            d.picked
        );

        // #21 is refused: its hold ends the poll, and nothing starts.
        let (snap, _, _) = poll_q(&q, &w, &[21], &settings());
        assert_eq!(
            snap["issues"]["21"]["comments"],
            json!({"failed": true, "line": FAILED_NOTES}),
            "#21's read is refused"
        );
        for n in 22..=32 {
            assert!(
                snap["issues"][n.to_string()]["comments"]
                    .get("failed")
                    .is_none(),
                "issue {n} keeps the answer of its own read"
            );
        }
        let d = crate::decide::decide(
            &Snapshot::parse(&roomy(snap.clone())),
            &settings(),
            &credited(&snap.to_string()),
            true,
        );
        assert!(d.picked.is_empty(), "nothing starts: {:?}", d.picked);
        assert_ne!(d.exit, 0, "the poll ends on the failed read: {:?}", d.log);
    }

    /// A merged blocker call that answers nothing leaves every blocked issue
    /// with no state at all, which is what decide reads as "the state of #b
    /// could not be read" -- and not as "this issue names no blocker", which
    /// would let it start.
    #[test]
    fn a_blocker_the_merged_call_did_not_answer_is_left_unread() {
        let mut w = world();
        // The merged read answers #11 and #12 but not #13, which #23 names.
        w["states"] = json!({"11": "OPEN", "12": "CLOSED"});
        let (snap, _, _) = poll(&w, &[]);
        let parsed = Snapshot::parse(&snap);
        assert_eq!(parsed.issues[&23].blockers, states(&[]));
        assert_eq!(
            snap["issues"]["23"]["blockers"],
            json!({}),
            "#23 was asked of the call and answered nothing"
        );
        // The two issues whose blockers were answered keep both states.
        assert_eq!(
            parsed.issues[&22].blockers,
            states(&[(11, "OPEN"), (12, "CLOSED")])
        );
    }

    /// A blocked issue that is also asking has its comments read once: the
    /// numbers the two reads want are one list, and the issue publishes the
    /// answer that one read gave.
    #[test]
    fn a_blocked_issue_the_question_read_answered_pays_no_second_comment_read() {
        let mut w = world();
        // #22 carries both labels, so the question read gives its comments.
        let queue = blocked().ticket(22, |t| {
            t.mark(tehas_ports::Mark::State(tehas_ports::State::Question))
        });
        w["asking"] = json!([{"number": 22, "labels": [{"name": "tehas:question"}]}]);
        let (snap, _, _) = poll_q(&queue, &w, &[], &settings());
        // The asking issue is one of the numbers asked for, not asked for
        // twice: its answer carries its own comment once.
        let nodes = nodes_of(&snap.to_string(), 22);
        assert_eq!(nodes.len(), 1, "the double-labelled issue is read once");
        assert_eq!(
            nodes[0]["body"],
            w["comments"]["22"]["data"]["repository"]["issue"]["comments"]["nodes"][0]["body"],
            "the issue keeps the answer the question read gave"
        );
        let parsed = Snapshot::parse(&snap);
        assert!(parsed.issues[&22].comments.is_some());
        assert_eq!(
            parsed.issues[&22].blockers,
            states(&[(11, "OPEN"), (12, "CLOSED")])
        );
    }

    /// A bot id that cannot be read counts no answer: the questions are a
    /// failed read for the poll, and so are the comments of a blocked issue
    /// whose park may lift. An absent ids file still reads (the test above).
    #[test]
    fn a_bot_id_that_cannot_be_read_counts_no_answer_this_poll() {
        let mut w = world();
        w["account-ids"] = json!("unreadable");
        w["asking"] = json!([{"number": 22}]);
        w["parks"] = json!({"21": {"question": "q-21"}});
        let queue = blocked().ticket(22, |t| {
            t.mark(tehas_ports::Mark::State(tehas_ports::State::Question))
        });
        let (snap, _, _) = poll_q(&queue, &w, &[], &settings());
        assert!(snap["bot_id"].is_null());
        assert_eq!(snap["asking"]["failed"], true, "{}", snap["asking"]);
        let line = snap["asking"]["line"].as_str().unwrap_or_default();
        assert!(
            line.contains("user id") && line.contains("no answer counts"),
            "{line}"
        );
        let parsed = Snapshot::parse(&snap);
        let lifting = &parsed.issues[&21];
        assert!(lifting.comments.is_none());
        assert!(lifting
            .comments_failed
            .as_deref()
            .unwrap_or("")
            .contains("user id"));
        assert_eq!(lifting.blockers, states(&[(11, "OPEN")]));
        assert!(parsed.issues[&23].comments.is_some(), "no park: kept");
        assert_eq!(
            parsed.issues[&22].blockers,
            states(&[(11, "OPEN"), (12, "CLOSED")])
        );
    }

    /// An issue the blocked list carries but the queue's page left out is not a
    /// blocked candidate: the batch and rule 6 test the same predicate, so an
    /// issue one of them holds is never written as blocked by the other. The
    /// page, not the list, is what makes an issue blocked.
    #[test]
    fn an_issue_off_the_page_is_not_batched_and_not_written_as_blocked() {
        let w = world();
        // #23 stays a candidate of rule 6 and keeps the label in the blocked
        // list, but the queue did not answer for it.
        let queue = blocked_of(&[21, 22]);
        let (snap, _, _, blocker_reads) = poll_h_asked(&queue, &w, &[], &settings(), true);
        // The two issues on the page are read; #23, off the page, is not.
        assert_eq!(nodes_of(&snap.to_string(), 21).len(), 1);
        assert_eq!(nodes_of(&snap.to_string(), 22).len(), 1);
        assert_eq!(
            snap["issues"].get("23"),
            None,
            "an issue off the page is not asked"
        );
        // Its blockers are not asked of the merged read either: the union holds
        // only the blockers the two issues on the page name.
        assert_eq!(
            blocker_reads,
            [vec![11, 12]],
            "#23 is not blocked, so the blocker only it names is not asked"
        );
        let parsed = Snapshot::parse(&snap);
        assert_eq!(parsed.issues[&21].blockers, states(&[(11, "OPEN")]));
        // Rule 6 wrote no comments and no blockers for it: the page holds the
        // label, and the page does not hold the issue, so nothing of it is read
        // and it is not in the snapshot at all.
        assert!(
            !parsed.issues.contains_key(&23),
            "an issue off the page is not written as blocked: {:?}",
            parsed.issues.keys().collect::<Vec<_>>()
        );
        assert_eq!(snap["issues"].get("23"), None);
    }

    /// A pull request that is not the repository's own names nothing: one from
    /// a fork, one of an account neither the factory nor allowed. Each closes
    /// #21 and #22 in its body, and neither issue is held. A shape GitHub
    /// answers that the port cannot carry (no author, no head) is the
    /// adapter's problem to answer, not the read's.
    #[test]
    fn a_pull_request_not_of_the_repository_names_nothing() {
        let cases: [(&str, &str, bool); 3] = [
            ("an outsider's fork", "mallory", true),
            ("an allowed account's fork", "alice", true),
            (
                "an outsider on a branch of the repository",
                "mallory",
                false,
            ),
        ];
        for (what, author, fork) in cases {
            let w = world();
            let queue = blocked().change(90, "feature/other-90", |c| {
                c.body("Closes #21, #22").author(author).fork(fork)
            });
            let (snap, _, _) = poll_q(&queue, &w, &[], &settings());
            assert_eq!(snap.get("pulls_name"), None, "{what} names nothing");
            assert!(
                Snapshot::parse(&snap).pulls_name.is_empty(),
                "{what} holds nothing"
            );
        }
    }

    /// The factory's own pull request and an allowed account's, both on a
    /// branch of the repository, name what their bodies close.
    #[test]
    fn the_factorys_and_an_allowed_accounts_pull_requests_name_their_issues() {
        let w = world();
        let queue = blocked()
            .change(90, "feature/other-90", |c| {
                c.body("Closes #21").author("app/tehas-bot")
            })
            .change(91, "feature/other-91", |c| {
                c.body("Fixes #22").author("alice")
            });
        let (snap, _, _) = poll_q(&queue, &w, &[], &settings());
        assert_eq!(snap["pulls_name"], json!({"21": [90], "22": [91]}));
    }

    /// GitHub links a fork's pull request that closes an issue too: the linked
    /// list keeps only the repository's own, so an outsider's holds nothing.
    #[test]
    fn a_linked_pull_request_not_of_the_repository_is_left_out() {
        let w = world();
        let fake = blocked()
            .change(90, "work-21", |c| c.closes(21).author("tehas-bot"))
            .change(91, "fork-21", |c| {
                c.closes(21).closes(22).author("mallory").fork(true)
            });
        // The link the fake gives the repository's own change, for the
        // `ClosingPr` the snapshot is held to.
        let page = board::fake::page_of(&board::fake::work(&fake));
        let own = page[0].node["closedByPullRequestsReferences"]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["isCrossRepository"] == json!(false))
            .unwrap()["url"]
            .clone();
        let (snap, _, _) = poll_q(&fake, &w, &[], &settings());
        let parsed = Snapshot::parse(&snap);
        let own = ClosingPr {
            url: own.as_str().unwrap().to_string(),
            open: true,
        };
        assert_eq!(parsed.issues[&21].prs, Some(vec![own]));
        assert_eq!(parsed.issues[&22].prs, Some(vec![]));
    }

    /// The queue's own bodies are what hold an issue a pull request into
    /// another branch closes: GitHub records a closing reference only for a
    /// pull request into the default branch, so an issue whose
    /// `closedByPullRequestsReferences` is empty is held by the body alone,
    /// and `Snapshot::parse` carries the numbers to `pulls_name` for rule 6.
    #[test]
    fn an_open_pull_request_naming_the_issue_in_its_body_is_written_as_holding_it() {
        let w = world();
        // A body that names no keyword, one that names a number with a colon
        // but is not one of the closing words, one that names a longer
        // number, and none at all: none holds anything.
        let queue = blocked()
            .change(90, "feature/other-90", |c| {
                c.body("Closes #21. Fixes #22.").author("alice")
            })
            .change(91, "feature/other-91", |c| {
                c.body("See #21 and issue 22 for background")
                    .author("alice")
            })
            .change(92, "feature/other-92", |c| {
                c.body("Resolves #212, which is not #21").author("alice")
            })
            .change(93, "x", |c| c.author("alice"));
        let (snap, _, _) = poll_q(&queue, &w, &[], &settings());
        assert_eq!(
            snap["pulls_name"],
            json!({"21": [90], "22": [90]}),
            "the bodies name #21 and #22, and no other number"
        );
        let parsed = Snapshot::parse(&snap);
        assert_eq!(parsed.pulls_name[&21], vec![90]);
        assert_eq!(parsed.pulls_name[&22], vec![90]);
        assert!(
            !parsed.pulls_name.contains_key(&23),
            "an issue no body names is absent: {:?}",
            parsed.pulls_name
        );
    }

    /// A standing handle answers the address of each named pull request at
    /// the read: `pulls_link` carries the link of the change's own read, by
    /// pull request, and rule 6 gets it instead of spelling an address. It is
    /// the handle's: the read carries what the same world's handle gives,
    /// unchanged.
    #[test]
    fn the_named_pull_requests_carry_the_link_of_their_handle() {
        use tehas_ports::fake::FakeSite;
        use tehas_ports::{Actor, Caller, ChangeNo, Cite, Ref, Scope, Site};
        let w = world();
        let queue = blocked()
            .change(90, "feature/other-90", |c| {
                c.body("Closes #21").author("app/tehas-bot")
            })
            .change(91, "feature/other-91", |c| {
                c.body("Fixes #21 and #22").author("alice")
            });
        let (snap, _, _) = poll_q(&queue, &w, &[], &settings());
        assert_eq!(snap["pulls_name"], json!({"21": [90, 91], "22": [91]}));
        // The same world through the same port: what the handle answers is
        // what the snapshot must carry.
        let h = FakeSite::new(&queue)
            .code_host(&Actor::Ours(Scope::Full), Caller::new("test"))
            .expect("the fake opens every handle");
        let said = |pr: u64| {
            let what = Cite::Change(Ref::Here(ChangeNo::new(pr).expect("a number")));
            h.link(&what)
                .expect("a change of this project links")
                .as_str()
                .to_string()
        };
        let parsed = Snapshot::parse(&snap);
        assert_eq!(
            parsed.pulls_link[&90],
            said(90),
            "the pull request that names #21"
        );
        assert_eq!(
            parsed.pulls_link[&91],
            said(91),
            "the one that names #21 and #22"
        );
        assert!(
            !parsed.pulls_link.contains_key(&92),
            "a pull request that names nobody is linked nowhere: {:?}",
            parsed.pulls_link
        );
    }

    /// Where the wiring made no code host handle, the read names the pull
    /// requests and links nothing: rule 6 then spells the address itself,
    /// the words it had before a handle ever stood beside the read.
    #[test]
    fn no_handle_stands_at_the_read_so_no_named_pull_request_is_linked() {
        let mut s = json!({});
        let pulls = json!([{"number": 90, "body": "Closes #21",
            "author": {"login": "alice"}, "isCrossRepository": false,
            "headRepository": {"nameWithOwner": "acme/widget"}}]);
        let q = queue_shapes::Queue {
            open: vec![queue_shapes::Open {
                number: 21,
                labels: Vec::new(),
                node: json!({}),
            }],
            closed_running: Vec::new(),
            open_pulls: Some(pulls),
            issue_types: None,
            labels: None,
        };
        names_from_bodies(&mut s, &q, &settings(), None);
        assert_eq!(
            s["pulls_name"],
            json!({"21": [90]}),
            "the body still names it"
        );
        assert_eq!(
            s.get("pulls_link"),
            None,
            "no handle stood, so nothing is linked"
        );
    }

    /// The entries of `pulls_link` are read the way every other object of
    /// the snapshot is: an entry that is no text reads as none, never as a
    /// link no handle gave, and the rest of the list is kept.
    #[test]
    fn the_entries_of_pulls_link_read_as_the_snapshot_reads_an_object() {
        let snap = json!({"pulls_link": {
            "90": "https://site.test/acme/widget/pull/90",
            "91": null,
            "x": "https://site.test/a",
        }});
        let parsed = Snapshot::parse(&snap);
        let kept = BTreeMap::from([(90, "https://site.test/acme/widget/pull/90".to_string())]);
        assert_eq!(parsed.pulls_link, kept);
    }

    /// The hold reads only the open pull requests the poll could ask of the
    /// code host: a wiring that made no code host handle writes no names, so
    /// no issue is held by a body no poll read.
    #[test]
    fn a_page_that_answered_no_open_pull_requests_writes_no_names() {
        let w = world();
        let (snap, _, _, _) = poll_h_asked(&blocked(), &w, &[], &settings(), false);
        assert_eq!(snap.get("pulls_name"), None);
        assert!(Snapshot::parse(&snap).pulls_name.is_empty());
    }

    /// The numbers of `pulls_name` are read the way every other number of the
    /// snapshot is: a key or a hit of a numeric string reads as the number it
    /// is, and one of no shape a reader takes is dropped with its own entry,
    /// never counted as a pull request that holds the issue.
    #[test]
    fn the_numbers_of_pulls_name_read_as_the_snapshot_reads_a_number() {
        let snap = json!({"pulls_name": {
            "7": [90.5, "91", 92],
            "8": ["93"],
            "9": [],
            "x": [94],
            "10": "93",
            "11": ["not a number"],
        }});
        let parsed = Snapshot::parse(&snap);
        assert_eq!(
            parsed.pulls_name[&7],
            vec![91, 92],
            "a hit that is no number is dropped, the rest of the entry is read"
        );
        assert_eq!(parsed.pulls_name[&8], vec![93], "a hit of a string");
        assert_eq!(
            parsed.pulls_name.get(&9),
            None,
            "an entry of no pull requests holds an issue on nothing"
        );
        assert_eq!(parsed.pulls_name.get(&10), None, "hits of no list");
        assert_eq!(
            parsed.pulls_name.get(&11),
            None,
            "an entry whose every hit is unreadable"
        );
        assert!(
            !parsed.pulls_name.contains_key(&0),
            "a key of no number names no issue: {:?}",
            parsed.pulls_name
        );
    }

    /// state/cycles that cannot be listed is no list of none: the snapshot
    /// says so, and lists no running cycle it cannot see.
    #[test]
    fn a_cycles_directory_that_cannot_be_listed_is_said_in_the_snapshot() {
        let _clock = crate::read::run::no_case_clock();
        let w = world();
        let dir = host(&w);
        let mut src = sources(&dir);
        let snap = match snapshot(&mut src, &settings()) {
            Ok(s) => s,
            Err(f) => panic!("the stubs answer: {}", f.line),
        };
        assert_eq!(snap.get("running_unlisted"), None, "a listed directory");
        std::fs::remove_dir_all(Home::new(&*dir).cycles_dir()).unwrap();
        std::fs::write(Home::new(&*dir).cycles_dir(), "not a directory").unwrap();
        let mut src = sources(&dir);
        let snap = match snapshot(&mut src, &settings()) {
            Ok(s) => s,
            Err(f) => panic!("the stubs answer: {}", f.line),
        };
        assert_eq!(snap["running_unlisted"], json!(true));
        assert_eq!(snap["running"], json!([]));
        assert!(Snapshot::parse(&snap).running_unlisted);
    }

    /// What a cycle left for #60 and #61, neither on the queue's page: the
    /// site holds #60 closed and has no #61. Each is read by its own
    /// number: #60 is closed by that read alone, and #61, which the site
    /// does not find, is unread, never closed.
    #[test]
    fn a_leftover_the_list_left_out_is_closed_only_by_its_own_read() {
        let _clock = crate::read::run::no_case_clock();
        let queue = blocked().ticket(60, |t| {
            t.title("issue 60").closed(tehas_ports::CloseReason::Done)
        });
        let dir = host(&world());
        let live = Home::new(&*dir).live_dir();
        std::fs::create_dir_all(&live).unwrap();
        for n in [60, 61] {
            std::fs::write(Home::new(&*dir).live_console(n), "x").unwrap();
        }
        let mut src = sources_of(&dir, &queue, true, false, None);
        let snap = match snapshot(&mut src, &settings()) {
            Ok(s) => s,
            Err(f) => panic!("the stubs answer: {}", f.line),
        };
        assert_eq!(snap["known"]["60"], json!("closed"), "{}", snap["known"]);
        assert_eq!(snap["known"].get("61"), None, "{}", snap["known"]);
        assert!(snap["unread"]["61"].is_string(), "{}", snap["unread"]);
        // An issue on the page is open, and costs no read of its own.
        std::fs::write(Home::new(&*dir).live_console(21), "x").unwrap();
        let mut src = sources_of(&dir, &queue, true, false, None);
        let snap = match snapshot(&mut src, &settings()) {
            Ok(s) => s,
            Err(f) => panic!("the stubs answer: {}", f.line),
        };
        assert_eq!(snap["known"]["21"], json!("open"));
    }

    /// A cycle holds the lock of #50, which the queue's page left out and
    /// the site holds open. The poll reads #50 by its own number and knows
    /// it open; nothing writes a closed state for it.
    #[test]
    fn a_lock_whose_issue_the_list_left_out_is_read_by_itself_and_open_stops_nothing() {
        let _clock = crate::read::run::no_case_clock();
        let queue = blocked().ticket(50, |t| t.title("issue 50"));
        let dir = host(&world());
        let lock = std::fs::File::create(Home::new(&*dir).cycles_dir().join("50.lock")).unwrap();
        lock.lock().unwrap();
        let mut src = sources_of(&dir, &queue, true, false, None);
        // The page gives the open work: #50 is open, so the page names it.
        // The read by number is what this case is about, so the page is
        // asked of a world without it.
        src.board = Some(Box::new(test_board(&blocked(), &dir)));
        let snap = match snapshot(&mut src, &settings()) {
            Ok(s) => s,
            Err(f) => panic!("the stubs answer: {}", f.line),
        };
        assert_eq!(
            snap["running"][0]["issue"],
            json!(50),
            "{}",
            snap["running"]
        );
        assert_eq!(snap["known"]["50"], json!("open"), "{}", snap["known"]);
        assert_ne!(
            snap["issues"]["50"]["work"]["state"],
            json!("closed"),
            "no closed default for a lock"
        );
        let parsed = Snapshot::parse(&snap);
        let d = crate::decide(&parsed, &settings(), &credited(&snap.to_string()), false);
        assert!(
            !d.actions
                .iter()
                .any(|a| matches!(a, crate::decide::Action::StopDone { issue: 50, .. })),
            "{:?}",
            d.actions
        );
    }

    /// A person took the question mark off #50, whose planning session is
    /// open. A history of marks that answers ends the session and says
    /// nothing. One past what the read holds ends it on the labels, which
    /// carry no question mark, and says so (#5657); one that fails keeps it.
    /// Either is said with the issue's number, once, and the issue is not
    /// held back as unread.
    #[test]
    fn a_session_kept_on_a_failed_history_of_marks_is_said() {
        use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp};
        use tehas_ports::{At, Happened, State as Word};
        let _clock = crate::read::run::no_case_clock();
        let queue = blocked().ticket(50, |t| {
            let mark = Mark::State(Word::Question);
            let at = |s: i64| Some(At::new(1_793_400_000 + s));
            t.title("issue 50")
                .event(Happened::Marked(mark.clone()), Some("tehas-bot"), at(0))
                .event(Happened::Unmarked(mark), Some("alice"), at(60))
        });
        let dir = host(&world());
        fixture(
            &dir,
            "sessions",
            &json!({"api": 1, "ok": true, "verb": "plan-show", "sessions": [
                {"issue": 50, "running": false, "pending": false}]}),
        );
        let past = "the history of marks of #50 is past what the read holds, so its planning session ends on its labels, which carry no question mark";
        let kept = |w: &str| {
            format!("the history of marks of #50 could not be read, so its planning session stays open: {w}")
        };
        for (fault, said, ends) in [
            (None, None, true),
            (Some(Fault::Cut), Some(past.to_string()), true),
            (
                Some(Fault::Unreachable),
                Some(kept("the site could not be reached")),
                false,
            ),
        ] {
            let mut site = Faulty::new(FakeSite::new(&queue));
            if let Some(f) = fault {
                site = site.on(Op::Tickets(TicketsOp::History), f);
            }
            let mut src = sources_of(&dir, &queue, true, false, Some(&site));
            let snap = match snapshot(&mut src, &settings()) {
                Ok(s) => s,
                Err(f) => panic!("the stubs answer: {}", f.line),
            };
            assert_eq!(src.said, Vec::from_iter(said));
            assert_eq!(snap["unread"], json!({}), "nothing is held back");
            let parsed = Snapshot::parse(&snap);
            let d = crate::decide(&parsed, &settings(), &credited(&snap.to_string()), false);
            let closed = d
                .actions
                .iter()
                .any(|a| matches!(a, crate::decide::Action::PlanClose { issue: 50, .. }));
            assert_eq!(closed, ends, "{:?} {:?}", d.actions, snap["known"]);
        }
    }

    /// A ticket of the queue the seam cannot give as an issue is named in
    /// the snapshot as unread, with the line of why.
    #[test]
    fn an_unread_issue_is_named_in_the_snapshot() {
        let _clock = crate::read::run::no_case_clock();
        let queue = blocked().ticket(22, |t| t.mark(tehas_ports::Mark::Unknown));
        let dir = host(&world());
        let mut src = sources_of(&dir, &queue, true, false, None);
        let snap = match snapshot(&mut src, &settings()) {
            Ok(s) => s,
            Err(f) => panic!("the stubs answer: {}", f.line),
        };
        assert!(snap["unread"]["22"].is_string(), "{}", snap["unread"]);
        assert_eq!(snap["known"].get("22"), None);
    }

    /// Of the unread issues #21 to #24, the store has a start of #22 and an
    /// open pull request of the factory's names #23: those two are the
    /// host's. A store that does not answer leaves all four its own, and a
    /// poll that read every issue does not ask.
    #[test]
    fn an_unread_issue_is_the_hosts_by_a_cycle_or_a_pull_request() {
        let _clock = crate::read::run::no_case_clock();
        let asks = |dir: &Path| {
            calls_of(dir, "store")
                .iter()
                .filter(|c| c.contains("cycles-started"))
                .count()
        };
        let queue = [21, 22, 23, 24]
            .iter()
            .fold(World::new().named("acme/widget"), |w, n| {
                w.ticket(*n, |t| {
                    t.mark(tehas_ports::Mark::Act(tehas_ports::Act::Approve))
                        .mark(tehas_ports::Mark::Unknown)
                })
            })
            .change(90, "feature/other-90", |c| {
                c.body("Closes #23").author("app/tehas-bot")
            });
        let started = json!({"api": 1, "ok": true, "verb": "cycles-started", "issues": [22, 60]});
        for (answer, ours) in [
            (started, json!([22, 23])),
            (json!({"api": 1, "ok": true}), json!([21, 22, 23, 24])),
        ] {
            let dir = host(&world());
            fixture(&dir, "cycles-started", &answer);
            let mut src = sources_of(&dir, &queue, true, false, None);
            let snap = match snapshot(&mut src, &settings()) {
                Ok(s) => s,
                Err(f) => panic!("the stubs answer: {}", f.line),
            };
            assert_eq!(snap["unread"].as_object().unwrap().len(), 4);
            assert_eq!(snap["unread_ours"], ours, "{answer}");
            assert_eq!(asks(&dir), 1);
        }
        let dir = host(&world());
        let mut src = sources(&dir);
        let snap = match snapshot(&mut src, &settings()) {
            Ok(s) => s,
            Err(f) => panic!("the stubs answer: {}", f.line),
        };
        assert_eq!(snap["unread"], json!({}));
        assert_eq!(asks(&dir), 0);
    }

    /// With the open pull requests unread each unread issue may have one of
    /// the factory's own, so each counts as awaiting its merge.
    #[test]
    fn every_unread_issue_is_the_hosts_while_the_open_pull_requests_are_unread() {
        use tehas_ports::fake::{CodeHostOp, FakeSite, Fault, Faulty, Op};
        use tehas_ports::{Actor, Caller, Scope, Site};
        let _clock = crate::read::run::no_case_clock();
        let queue = [21, 22]
            .iter()
            .fold(World::new().named("acme/widget"), |w, n| {
                w.ticket(*n, |t| {
                    t.mark(tehas_ports::Mark::Act(tehas_ports::Act::Approve))
                        .mark(tehas_ports::Mark::Unknown)
                })
            });
        let dir = host(&world());
        fixture(
            &dir,
            "cycles-started",
            &json!({"api": 1, "ok": true, "verb": "cycles-started", "issues": []}),
        );
        let mut src = sources_of(&dir, &queue, true, false, None);
        src.code_host = Some(
            Faulty::new(FakeSite::new(&queue))
                .on(Op::CodeHost(CodeHostOp::Changes), Fault::Malformed)
                .code_host(&Actor::Ours(Scope::Full), Caller::new("test"))
                .unwrap(),
        );
        let snap = match snapshot(&mut src, &settings()) {
            Ok(s) => s,
            Err(f) => panic!("the poll goes on: {}", f.line),
        };
        assert_eq!(snap["unread_ours"], json!([21, 22]));
        assert_eq!(
            snap["pulls_unread"],
            Fault::Malformed.outcome().line().to_string()
        );
        assert!(snap.get("pulls_name").is_none());
    }

    /// Each issue asked has one answer, whichever could not be read, and one
    /// left after the last question has an answer the next poll may read.
    #[test]
    fn every_issue_has_its_edit_history_or_its_reason() {
        let nos = |n: u64| -> Vec<BlueprintNo> {
            (1..=n).map(|i| BlueprintNo::new(i).unwrap()).collect()
        };
        let read = |n: u64, bad: &[u64]| {
            let mut asks = 0;
            let got = edits_by_halves(&nos(n), |some| {
                asks += 1;
                if some.iter().any(|no| bad.contains(&no.get())) {
                    return Err(Outcome::Unread(Unread::TooLarge));
                }
                Ok(some
                    .iter()
                    .map(|&no| (no, Ok(tehas_ports::Whole::default())))
                    .collect())
            })
            .unwrap();
            let mut each: Vec<(u64, Option<Outcome>)> = got
                .into_iter()
                .map(|(no, got)| (no.get(), got.err()))
                .collect();
            each.sort_by_key(|(n, _)| *n);
            assert_eq!(
                each.iter().map(|(n, _)| *n).collect::<Vec<_>>(),
                (1..=n).collect::<Vec<_>>()
            );
            let failed: Vec<(u64, Outcome)> = each
                .into_iter()
                .filter_map(|(n, o)| Some((n, o?)))
                .collect();
            (asks, failed)
        };
        let unread = Outcome::Unread(Unread::TooLarge);
        assert_eq!(read(25, &[]), (1, vec![]));
        assert_eq!(read(1, &[1]), (1, vec![(1, unread.clone())]));
        assert_eq!(read(3, &[2]), (5, vec![(2, unread.clone())]));
        assert_eq!(read(25, &[13]).1, [(13, unread)]);
        let all: Vec<u64> = (1..=64).collect();
        let (asks, failed) = read(64, &all);
        assert_eq!(asks, EDIT_ASKS_MAX);
        assert_eq!(failed.len(), 64);
        let left = Outcome::Unread(Unread::Malformed);
        assert!(failed.iter().all(|(_, o)| *o == left), "{failed:?}");
        assert!(FailedRead::of(&left).unread());
    }

    /// An answer that gives some issues cut is asked again for those alone:
    /// an issue asked alone keeps the answer it was given, the others have
    /// their histories, and what is left after the last question is unread.
    #[test]
    fn an_issue_given_cut_beside_others_is_asked_again() {
        let nos = |n: u64| -> Vec<BlueprintNo> {
            (1..=n).map(|i| BlueprintNo::new(i).unwrap()).collect()
        };
        // An ask of more than one that holds one of `long` gives all of `spoilt` cut.
        let read = |n: u64, long: &[u64], spoilt: &dyn Fn(u64) -> bool| {
            let mut asked: Vec<Vec<u64>> = Vec::new();
            let got = edits_by_halves(&nos(n), |some| {
                asked.push(some.iter().map(|no| no.get()).collect());
                let held = some.iter().any(|no| long.contains(&no.get()));
                Ok(some
                    .iter()
                    .map(|&no| {
                        let n = no.get();
                        let cut = held && (long.contains(&n) || some.len() > 1 && spoilt(n));
                        let got = match cut {
                            true => Err(Outcome::Unread(Unread::Cut)),
                            false => Ok(tehas_ports::Whole::default()),
                        };
                        (no, got)
                    })
                    .collect())
            })
            .unwrap();
            let mut each: Vec<u64> = got.iter().map(|(no, _)| no.get()).collect();
            each.sort_unstable();
            assert_eq!(each, (1..=n).collect::<Vec<_>>(), "one answer for each");
            let failed: Vec<(u64, Outcome)> = got
                .into_iter()
                .filter_map(|(no, got)| Some((no.get(), got.err()?)))
                .collect();
            (asked, failed)
        };
        let cut = Outcome::Unread(Unread::Cut);
        let (asked, failed) = read(3, &[2], &|_| true);
        assert_eq!(
            asked,
            [vec![1, 2, 3], vec![1], vec![2, 3], vec![2], vec![3]]
        );
        assert_eq!(failed, [(2, cut.clone())]);
        // Only the issue given cut is asked again.
        let (asked, failed) = read(3, &[2], &|_| false);
        assert_eq!(asked, [vec![1, 2, 3], vec![2]]);
        assert_eq!(failed, [(2, cut)]);
        let all: Vec<u64> = (1..=64).collect();
        let (asked, failed) = read(64, &all, &|_| true);
        assert_eq!(asked.len(), EDIT_ASKS_MAX);
        let left = Outcome::Unread(Unread::Malformed);
        assert_eq!(failed.len(), 64);
        assert!(failed.iter().all(|(_, o)| *o == left), "{failed:?}");
    }

    /// A site that fails a question of the edit histories fails them all.
    #[test]
    fn a_failure_of_the_site_is_the_answer_of_every_edit_history() {
        let nos: Vec<BlueprintNo> = (1..=4).filter_map(BlueprintNo::new).collect();
        let mut asks = 0;
        let got = edits_by_halves(&nos, |_| {
            asks += 1;
            Err(match asks {
                1 => Outcome::Unread(Unread::TooLarge),
                _ => Outcome::SignedOut,
            })
        });
        assert_eq!(got.unwrap_err(), Outcome::SignedOut);
        assert_eq!(asks, 2);
    }

    /// A board that answers the open work and keeps `reports` of it, given
    /// once, or the outcome of a take that failed.
    struct Reporting {
        inner: Board,
        reports: tehas_ports::Got<Vec<tehas_ports::Report>>,
    }

    impl tehas_ports::Reports for Reporting {
        fn take_reports(&mut self) -> tehas_ports::Got<Vec<tehas_ports::Report>> {
            std::mem::replace(&mut self.reports, Ok(Vec::new()))
        }
    }

    impl tehas_ports::Board for Reporting {
        fn open_work(
            &mut self,
            ask: &tehas_ports::BoardAsk,
            bound: tehas_ports::Bound,
        ) -> tehas_ports::Got<tehas_ports::OpenWork> {
            self.inner.open_work(ask, bound)
        }
        fn work_item(
            &mut self,
            key: &TicketKey,
            ask: &tehas_ports::BoardAsk,
        ) -> tehas_ports::Got<tehas_ports::WorkItem> {
            self.inner.work_item(key, ask)
        }
        fn closed_work(
            &mut self,
            ask: &tehas_ports::BoardAsk,
            since: tehas_ports::At,
            bound: tehas_ports::Bound,
        ) -> tehas_ports::Got<
            tehas_ports::Whole<(TicketKey, tehas_ports::Got<tehas_ports::WorkItem>)>,
        > {
            self.inner.closed_work(ask, since, bound)
        }
        fn target_work(
            &mut self,
            ask: &tehas_ports::BoardAsk,
            target: &tehas_ports::TargetId,
            bound: tehas_ports::Bound,
        ) -> tehas_ports::Got<
            tehas_ports::Whole<(TicketKey, tehas_ports::Got<tehas_ports::WorkItem>)>,
        > {
            self.inner.target_work(ask, target, bound)
        }
        fn open_changes(
            &mut self,
            ask: &tehas_ports::ChangeAsk,
            bound: tehas_ports::Bound,
        ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::ChangeItem>> {
            self.inner.open_changes(ask, bound)
        }
        fn as_blockers(
            &mut self,
            numbers: &[NonZeroU64],
        ) -> Vec<(NonZeroU64, tehas_ports::Got<tehas_ports::Blocker>)> {
            self.inner.as_blockers(numbers)
        }
    }

    /// What the board's handle met under an open work it answered is said,
    /// each kind once, and so is a take that failed. The poll goes on.
    #[test]
    fn the_boards_reports_of_the_open_work_are_said_once_each() {
        use tehas_ports::{Passing, PortName, Report, Sent};
        let _clock = crate::read::run::no_case_clock();
        let timeout = Outcome::Unavailable {
            why: Passing::Timeout,
            sent: Sent::Maybe,
        };
        let mut late = Report::new(PortName::Board, timeout.clone());
        late.calls = 3;
        let refused = Report::new(PortName::Board, Outcome::Forbidden);
        for (reports, said) in [
            (Ok(vec![]), vec![]),
            (
                Ok(vec![late.clone(), refused, late]),
                vec![
                    "the read of the open work met a failure: timed out; it may have been sent",
                    "the read of the open work met a failure: this actor may not do this",
                ],
            ),
            (
                Err(timeout),
                vec!["the read of the open work gave no word on the failures it met: timed out; it may have been sent"],
            ),
        ] {
            let dir = host(&world());
            let mut src = sources(&dir);
            src.board = Some(Box::new(Reporting {
                inner: test_board(&blocked(), &dir),
                reports,
            }));
            let snap = match snapshot(&mut src, &settings()) {
                Ok(s) => s,
                Err(f) => panic!("the stubs answer: {}", f.line),
            };
            assert_eq!(src.said, said);
            assert_eq!(snap["blocked"].as_array().map(Vec::len), Some(3));
        }
    }
}
