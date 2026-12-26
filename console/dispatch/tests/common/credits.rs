//! Who credits each approval of a test's snapshot, as a poll would judge
//! its label events: shared by the fixtures and the crate's own tests.

use serde_json::Value;
use std::collections::BTreeMap;
use std::num::NonZeroU64;
use tehas_core::credit::{
    self, Account, Approvers, Approves, CreditRead, Credits, IssueRead, PinState,
};
use tehas_core::label_pins::{Record, GRANTING};
use tehas_ports::fake::{FakeSite, World};
use tehas_ports::{
    AccountId, AccountKind, Actor, At, Caller, EventId, Got, Happened, HappenedKind, Login, Mark,
    MarkHeld, MarkId, MarkName, Realm, Scope, Site, TicketEvent, TicketKey, Tickets, Took, Whole,
    Window, ALL_MAX,
};

/// The id a label of `name` has on the site, and its pin: `LA_` and the
/// name after `tehas:`, as `tehas labels` pins it.
fn label_id(name: &str) -> String {
    format!("LA_{}", name.strip_prefix("tehas:").unwrap_or(name))
}

/// A label as the fake site carries it: a project's mark of that name.
fn mark_of(name: &str) -> Mark {
    MarkName::new(name).map_or(Mark::Unknown, Mark::Project)
}

fn name_of(m: &Mark) -> String {
    match m {
        Mark::Project(n) => n.as_str().to_string(),
        _ => String::new(),
    }
}

/// The user id of a login in a case: one account in any case and in any of
/// an app's spellings, as the site gives one id to each.
fn uid(login: &str) -> String {
    use tehas_core::accounts::{account, folded};
    format!("U_{}", folded(account(login)))
}

/// The accounts of a case: those allowed, the bot and the millwright
/// (empty for none), by login.
pub struct Who<'a> {
    pub allowed: &'a [String],
    pub bot: &'a str,
    pub millwright: &'a str,
}

/// The reads of a case that failed or fell short: the issues whose labels
/// were not read whole (`carried`) and whose histories were cut at the
/// bound (`cut`), and whether the repository's labels were read (`marks`).
/// `comments` are the approval comments the poll read, with the setting on:
/// an issue and the login that wrote the one line that approves it.
#[derive(Default)]
pub struct Short<'a> {
    pub carried: &'a [u64],
    pub cut: &'a [u64],
    pub marks: bool,
    pub comments: &'a [(u64, &'a str)],
}

/// The comments of `n` the comment approval read: one that `by` wrote, the
/// one line that names the issue and the sum, unedited and never used.
fn approves(n: u64, by: &str) -> Approves {
    let sum = "SUM";
    let mut c = tehas_ports::Comment::new(
        tehas_ports::CommentId::new(format!("IC_{n}")),
        At::new(1_577_836_800),
        tehas_ports::Revision::new("r1"),
        tehas_ports::WebLink::new("https://fake.test/c").expect("a whole web address"),
    );
    let mut a = tehas_ports::Account::new(Realm::CodeHost, Login::new(by), AccountKind::Person);
    a.id = Some(AccountId::new(uid(by)));
    c.author = Some(a);
    c.body = format!("Start #{n} on {sum}");
    c.raw = Some(c.body.clone());
    Approves {
        comments: Ok(Whole::new(vec![c])),
        sum: sum.to_string(),
        used: Some(Default::default()),
        last_start: None,
        capped: false,
    }
}

/// Who credits each approval of a snapshot: every issue's label events
/// replayed on the ports' fake, read back as the poll reads a history and
/// judged as the poll judges them. The labels are pinned as the snapshot
/// read them, or as `tehas labels` makes them, and an event that names no
/// label id is of the pinned one. Each account carries its user id, and
/// each event an id of its own, unless it gives `"id": null`. An event
/// with no time is stamped a second apart from the others in list order,
/// before every stamped event of the snapshot, as the old rules ordered
/// them; one that gives `"created_at": null` stays unstamped. The reads of
/// `short` failed or fell short.
pub fn of_snapshot(snap: &str, who: &Who, short: &Short) -> Credits {
    let snap: Value = serde_json::from_str(snap).expect("a snapshot is JSON");
    // The time an event's stamp gives, None for none.
    let stamp = |e: &Value| {
        e.get("created_at")
            .and_then(Value::as_str)
            .and_then(tehas_core::time::from_iso)
    };
    // An issue's events, its pages flattened, None when they were not read.
    let events_of = |v: &Value| {
        let pages = v.as_array()?;
        let mut out = Vec::new();
        for e in pages {
            match e.as_array() {
                Some(page) => out.extend(page.iter().cloned()),
                None => out.push(e.clone()),
            }
        }
        Some(out)
    };
    // The labels the snapshot says `n` carries: those of every list that
    // names it, and of its issue's reads.
    let carried_of = |n: u64| {
        let names = |labels: &Value| -> Vec<String> {
            let list = labels.get("nodes").unwrap_or(labels);
            list.as_array()
                .into_iter()
                .flatten()
                .filter_map(|l| l.get("name").and_then(Value::as_str).map(str::to_string))
                .collect()
        };
        let mut out: Vec<String> = Vec::new();
        for list in snap.as_object().into_iter().flat_map(|o| o.values()) {
            for i in list.as_array().into_iter().flatten() {
                let number = i["number"]
                    .as_u64()
                    .or_else(|| i["number"].as_str()?.parse().ok());
                if number == Some(n) {
                    out.extend(names(&i["labels"]));
                }
            }
        }
        for read in ["work", "view"] {
            out.extend(names(&snap["issues"][n.to_string()][read]["labels"]));
        }
        out.sort();
        out.dedup();
        out
    };
    // The repository's labels: each granting one as `tehas labels` makes
    // it, or as the snapshot read it.
    let mut ids: BTreeMap<String, String> = GRANTING
        .iter()
        .map(|l| (l.to_string(), label_id(l)))
        .collect();
    for l in snap["tehas_labels"].as_array().into_iter().flatten() {
        if let (Some(name), Some(id)) = (l["name"].as_str(), l["id"].as_str()) {
            ids.insert(name.to_string(), id.to_string());
        }
    }
    let mut world = World::new();
    let mut numbers = Vec::new();
    let unstamped = |list: &[Value]| list.iter().filter(|e| stamp(e).is_none()).count() as i64;
    let issues: Vec<(u64, Option<Vec<Value>>)> = snap["issues"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(n, i)| Some((n.parse().ok()?, events_of(&i["events"]))))
        .collect();
    let all: Vec<&Value> = issues
        .iter()
        .flat_map(|(_, e)| e.iter().flatten())
        .collect();
    let first = all.iter().filter_map(|e| stamp(e)).min();
    let count: i64 = issues
        .iter()
        .map(|(_, e)| e.as_deref().map_or(0, unstamped))
        .sum();
    // 2020-01-01T00:00:00Z, or earlier than the first stamped event.
    let mut next = first.map_or(1_577_836_800, |f| f.min(1_577_836_800 + count) - count - 1);
    for (n, events) in &issues {
        let Some(events) = events else { continue };
        let mut seeded = Vec::new();
        for (k, e) in events.iter().enumerate() {
            let kind = e.get("event").and_then(Value::as_str);
            // `moved` is an event the site words as unknown, as a move of
            // the issue is. It carries no label.
            let moved = kind == Some("moved");
            let name = e.pointer("/label/name").and_then(Value::as_str);
            let Some(name) = name.or(moved.then_some("")) else {
                continue;
            };
            let what = match kind {
                Some("moved") => Happened::Unknown,
                Some("labeled") => Happened::Marked(mark_of(name)),
                Some("unlabeled") => Happened::Unmarked(mark_of(name)),
                _ => continue,
            };
            // A time given as null is none the site gave: it stays unstamped.
            let at = match e.get("created_at") {
                Some(Value::Null) => None,
                _ => Some(stamp(e).unwrap_or_else(|| {
                    next += 1;
                    next
                })),
            };
            let mut t = TicketEvent::new(what);
            t.at = at.map(At::new);
            // An id given as null is none the site gave.
            t.event_id = match e.get("id") {
                Some(Value::Null) => None,
                Some(id) => id.as_str().map(EventId::new),
                None => Some(EventId::new(format!("LE_{n}_{k}"))),
            };
            let id = e
                .pointer("/label/id")
                .and_then(Value::as_str)
                .map(str::to_string)
                .or_else(|| ids.get(name).cloned())
                .unwrap_or_else(|| label_id(name));
            t.mark_id = (!moved).then(|| MarkId::new(id));
            t.by = e
                .pointer("/actor/login")
                .and_then(Value::as_str)
                .filter(|l| !l.is_empty())
                .map(|l| {
                    let mut a = tehas_ports::Account::new(
                        Realm::CodeHost,
                        Login::new(l),
                        AccountKind::Person,
                    );
                    // An id given is the account's; else the login's.
                    a.id = Some(AccountId::new(
                        e.pointer("/actor/id")
                            .and_then(Value::as_str)
                            .map_or_else(|| uid(l), str::to_string),
                    ));
                    a
                });
            seeded.push(t);
        }
        world = world.ticket(*n, |mut t| {
            for e in seeded {
                t = t.seeded(e);
            }
            t
        });
        numbers.push(*n);
    }
    let site = FakeSite::new(&world);
    let mut tickets = site
        .tickets(&Actor::Ours(Scope::Full), Caller::new("fixtures"))
        .unwrap();
    let t: &mut dyn Tickets = &mut *tickets;
    let histories: BTreeMap<u64, Got<Took<TicketEvent>>> = issues
        .iter()
        .map(|(n, events)| {
            let got = match (events, NonZeroU64::new(*n)) {
                (Some(_), Some(k)) => t
                    .history(
                        &TicketKey::Number(k),
                        Window::Whole(ALL_MAX),
                        Some(&[
                            HappenedKind::Marked,
                            HappenedKind::Unmarked,
                            HappenedKind::Unknown,
                        ]),
                    )
                    .map(|mut took| {
                        took.more |= short.cut.contains(n);
                        took
                    }),
                _ => Err(tehas_ports::Outcome::Unread(tehas_ports::Unread::Cut)),
            };
            (*n, got)
        })
        .collect();
    let carried: BTreeMap<u64, Vec<Mark>> = issues
        .iter()
        .map(|(n, _)| (*n, carried_of(*n).iter().map(|l| mark_of(l)).collect()))
        .collect();
    let approved: BTreeMap<u64, Approves> = short
        .comments
        .iter()
        .map(|(n, by)| (*n, approves(*n, by)))
        .collect();
    let reads: Vec<IssueRead> = histories
        .iter()
        .map(|(n, history)| IssueRead {
            number: *n,
            carried: (!short.carried.contains(n)).then(|| carried[n].as_slice()),
            history,
            consumed: tehas_core::credit::Consumed::Never,
            approve: approved.get(n),
            board: None,
        })
        .collect();
    let marks: Got<Whole<MarkHeld>> = if short.marks {
        Err(tehas_ports::Outcome::Unread(
            tehas_ports::Unread::Inconsistent,
        ))
    } else {
        Ok(Whole::new(
            GRANTING
                .iter()
                .map(|l| MarkHeld::new(mark_of(l), MarkId::new(ids[*l].clone())))
                .collect(),
        ))
    };
    let pins = PinState::of(&Ok(Record::Kept(
        GRANTING
            .iter()
            .map(|l| (l.to_string(), ids[*l].clone()))
            .collect(),
    )));
    let account = |login: &str| Account {
        login: login.to_string(),
        id: (!login.is_empty()).then(|| uid(login)),
        person: false,
    };
    let approvers = Approvers {
        allowed: who.allowed.iter().map(|l| uid(l)).collect(),
        unrecorded: Default::default(),
        bot: account(who.bot),
        millwright: (!who.millwright.is_empty()).then(|| account(who.millwright)),
    };
    let mut credits = credit::judge(CreditRead {
        pins: &pins,
        marks_before: &marks,
        marks_after: &marks,
        approvers: &approvers,
        mark_name: &name_of,
        issues: &reads,
    });
    // A snapshot lists neither the marks of an epic nor the factory's own
    // removal at a start: what an issue carries agrees with its history here.
    // The laws over whole polls hold the two against each other.
    for (n, carried) in carried.iter().filter(|(n, _)| !short.carried.contains(n)) {
        let on = GRANTING.iter().map(|l| l.to_string());
        let names = carried.iter().map(name_of).chain(on).collect();
        credits.read_labels(*n, Some(names));
    }
    credits
}
