//! The comment reads on the tickets port: each issue's notes as the
//! comment answer the rules read today. The rules judge a comment by who
//! edited it last and when, so no comment's edit history is asked. The
//! mapping is the poll's one reader of the port's typed comment: it spells
//! the page's words, and no rule sees the port. One item's comments are the
//! blueprint's: its key names the same item, the ticket answers no notes
//! there, so the blueprint answers and the ticket is never asked. The ticket
//! is asked only where its notes are its own to answer, and none there is
//! the answer, not a call for the blueprint beside it. The one exception:
//! when the blueprint's whole read comes back cut past the bound, the
//! newest hundred are asked of the ticket's tail, as the base read asked
//! them. The whole read names a bound no tail carries, so a tail that
//! answers none after a cut fails the read closed. Where the tail names the
//! program that asked a question by no user number, one comment of it is read
//! alone for the number, and so is one of each account with a listed login.

use crate::read::who::Who;
use crate::snapshot::FailedRead;
use serde_json::{json, Value};
use tehas_core::time::iso;
use tehas_ports::{
    Account, AccountId, AccountKind, At, Blueprints, Bound, Comment, CommentId, Got, Marker,
    Outcome, TicketKey, Tickets, Unread, Window,
};

/// A comment answer no read failed: the failed read of a handle the wiring
/// could not make, which no gh call failed for and no rule may read as an
/// empty list.
const NO_HANDLE: &str = "ERROR: the poll has no handle to read the comments by";

/// The page's field that names when a comment was made, spelled once here
/// and read by its name everywhere else.
pub(crate) const CREATED_AT: &str = "createdAt";

/// The hundred the old read asked with: `comments(last: 100)`, and the
/// same bound its `userContentEdits(last: 100)` had. The notes take it as
/// the port's tail window, the blueprint's comments as its bound: a busy
/// issue's older comments were never judged and are not judged now. An edit
/// history would take it as its bound too; no read of today asks for one.
const NEWEST: std::num::NonZeroU32 = std::num::NonZeroU32::new(100).unwrap();

/// One issue's comment answer as the rules read it: the page's shape, with
/// its comment nodes or its failed read. The poll's one reader writes it
/// and the snapshot holds it; no rule sees the port.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    page: serde_json::Value,
}

impl std::ops::Deref for Answer {
    type Target = serde_json::Value;

    fn deref(&self) -> &Self::Target {
        &self.page
    }
}

impl std::fmt::Display for Answer {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        self.page.fmt(f)
    }
}

/// How the site spells what the typed answers name by word.
pub struct Words<'a> {
    /// A marker as the site writes it: the site's `Site::marker_text`,
    /// from the program's wiring. Our markers come back into a comment's
    /// body with it, as the line they stand on: the rules read a comment's
    /// markers from its text, and a comment of the factory's names its
    /// kind on its own line.
    pub marker: &'a dyn Fn(&Marker) -> String,
    /// Who a comment's writer and editor count as.
    pub who: &'a Who,
}

/// The comments of every asked issue, in the order asked: each one issue's
/// answer, `{"data":{"repository":{"issue":{"comments":{"nodes":[...]}}}}}`,
/// or the failed read of the issue when a read of it failed. Each comment
/// names its last editor and the time of that edit, and no edit history is
/// asked: no rule on a comment reads one.
pub fn all(
    mut tickets: Option<&mut (dyn Tickets + '_)>,
    mut blueprints: Option<&mut (dyn Blueprints + '_)>,
    words: &Words,
    numbers: &[u64],
) -> Vec<Answer> {
    numbers
        .iter()
        .map(|n| {
            one(
                tickets.as_deref_mut(),
                blueprints.as_deref_mut(),
                words,
                *n,
                false,
            )
        })
        .collect()
}

/// The comments of one issue, for the finish asks. No history of an edited
/// comment is read, as in [`all`].
pub fn unjudged(
    tickets: Option<&mut (dyn Tickets + '_)>,
    blueprints: Option<&mut (dyn Blueprints + '_)>,
    words: &Words,
    n: u64,
) -> Answer {
    one(tickets, blueprints, words, n, false)
}

/// One issue's answer. `histories` says whether the edited comments' edit
/// histories are read.
fn one(
    tickets: Option<&mut (dyn Tickets + '_)>,
    blueprints: Option<&mut (dyn Blueprints + '_)>,
    words: &Words,
    n: u64,
    histories: bool,
) -> Answer {
    let fail = |o: &Outcome| Answer {
        page: json!(FailedRead::of(o)),
    };
    let Some(number) = std::num::NonZeroU64::new(n) else {
        return Answer {
            page: json!({"failed": true, "line": NO_HANDLE}),
        };
    };
    let key = TicketKey::Number(number);
    let Some(t) = tickets else {
        return Answer {
            page: json!({"failed": true, "line": NO_HANDLE}),
        };
    };
    // The choice is made before the first read, not after an empty one: a
    // same-item ticket answers no notes, so asking it would pay two reads of
    // the one item for the issue that has no comments at all. A site whose
    // ticket refuses notes as unsupported is answered from the blueprint
    // here too, as the port's word on the one item's comments asks. Only a
    // read cut past the bound asks the ticket beside it: a hundred and one
    // comments are no answer the whole read can give, but the newest
    // hundred stand in any ticket's tail, and the base read judged them.
    // A cut says at least the bound of comments are there, so the tail
    // cannot be the same-item emptiness standing for none.
    let comments = match (key.same_item(), blueprints) {
        (Some(no), Some(b)) => match b.comments(no, Bound::from(NEWEST)) {
            Ok(whole) => whole.into_items(),
            Err(Outcome::Unread(Unread::Cut)) => match t.notes(&key, Window::Last(NEWEST)) {
                Ok(mut took) if !took.items.is_empty() => {
                    number_askers(&mut took.items, words.who, |ids| b.comments_by_id(ids));
                    took.items
                }
                Ok(_) => return fail(&Outcome::Unread(Unread::Cut)),
                Err(o) => return fail(&o),
            },
            Err(o) => return fail(&o),
        },
        _ => match t.notes(&key, Window::Last(NEWEST)) {
            Ok(took) => took.items,
            Err(o) => return fail(&o),
        },
    };
    let mut nodes = Vec::with_capacity(comments.len());
    for c in &comments {
        // The edit history of the comment, for a reader that asks for it:
        // none does, since the rules judge a comment by its last editor and
        // the time of that edit, which its node names. Asked for, it is the
        // versions newest first, the text as created last, each its editor,
        // and the count of them; `{"unjudged": true}` where the port says
        // that it cannot be read whole or does not agree with itself; and
        // the read's own failed marker for any other failure.
        let history = match (histories, c.edited) {
            (true, Some(_)) => Some(match t.note_edits(&c.id, Bound::from(NEWEST)) {
                Ok(whole) => {
                    let edits = whole.into_items();
                    let mut versions: Vec<Value> = edits
                        .iter()
                        .rev()
                        .map(|e| json!({"editor": words.who.node(&e.by)}))
                        .collect();
                    versions.push(json!({"editor": words.who.node(&c.author)}));
                    json!({"totalCount": edits.len() + 1, "nodes": versions})
                }
                Err(Outcome::Unread(why)) if super::board::past_judging(&why) => {
                    json!({"unjudged": true})
                }
                Err(o) => json!(FailedRead::of(&o)),
            }),
            (true, None) => Some(json!({"totalCount": 0, "nodes": []})),
            (false, _) => None,
        };
        let mut node = json!({
            "databaseId": c.id.as_str().parse::<u64>().ok(),
            "author": words.who.node(&c.author),
            "body": body(c, words),
            (CREATED_AT): iso(c.created.secs()),
            "lastEditedAt": c.edited.map(stamp),
            "editor": words.who.editor(c),
        });
        if let Some(h) = history {
            node["userContentEdits"] = h;
        }
        nodes.push(node);
    }
    Answer {
        page: json!({"data": {"repository": {"issue": {"comments": {"nodes": nodes}}}}}),
    }
}

/// The editor of an edited comment where the read names none. No account can
/// have this login.
pub const UNNAMED: &str = "(unnamed)";

/// The ticket's tail may name an account by another id than the user number
/// (GitHub's node id), by which no rule knows anyone. One comment of each
/// account a rule may count is read alone (`by_id`): the newest question of a
/// program, and the newest comment of an account with a listed login. The
/// account that read names stands on every comment, as writer and as editor,
/// that names the same id. The comments, their order and the editors it names
/// stay the tail's. A read that fails, or names no number either, changes
/// nothing, so the account counts as nobody. An edit whose editor the tail
/// does not name is nobody's word, as in every read (`Who::editor`).
fn number_askers(
    items: &mut [Comment],
    who: &Who,
    by_id: impl FnOnce(&[CommentId]) -> Vec<(CommentId, Got<Comment>)>,
) {
    let numbered = |id: &AccountId| id.as_str().parse::<u64>().is_ok();
    let unnumbered = |a: &Account| a.id.clone().filter(|id| !numbered(id));
    let mut asked = std::collections::BTreeMap::new();
    for c in items.iter() {
        let question = (c.markers.iter()).any(|m| matches!(m, Marker::Question { .. }));
        let Some(a) = c.author.as_ref() else { continue };
        let program = question && a.kind != AccountKind::Person;
        if let Some(id) = unnumbered(a).filter(|_| program || who.claims(a)) {
            asked.insert(id.as_str().to_string(), c.id.clone());
        }
    }
    let ids: Vec<CommentId> = asked.values().cloned().collect();
    let read = if ids.is_empty() { vec![] } else { by_id(&ids) };
    for got in read.into_iter().filter_map(|(_, got)| got.ok()) {
        let Some(told) = (got.author).filter(|a| a.id.as_ref().is_some_and(numbered)) else {
            continue;
        };
        let its = |a: &Account| {
            let same = a.login == told.login && a.kind == told.kind;
            same && unnumbered(a).is_some_and(|id| asked.get(id.as_str()) == Some(&got.id))
        };
        for c in items.iter_mut() {
            for a in [&mut c.author, &mut c.editor].into_iter().flatten() {
                if its(a) {
                    *a = told.clone();
                }
            }
        }
    }
}

/// A comment's text as the read gave it: the port's body without our
/// markers, and every marker the site can write back on its own line - a
/// question's at the text's end, as the factory writes the comments it
/// asks, the rest at its start. A marker the site cannot name (one that
/// does not read, a kind this copy does not know) holds its words in the
/// body it was read from; `Bare` ones stay there already.
fn body(c: &Comment, words: &Words) -> String {
    if let Some(raw) = &c.raw {
        return raw.clone();
    }
    let (mut head, mut tail): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    for m in &c.markers {
        if matches!(m, Marker::Bare { .. }) {
            continue;
        }
        let line = (words.marker)(m);
        if line.is_empty() {
            continue;
        }
        if matches!(m, Marker::Question { .. }) {
            tail.push(line);
        } else {
            head.push(line);
        }
    }
    [head.join("\n"), c.body.clone(), tail.join("\n")]
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect::<Vec<String>>()
        .join("\n\n")
}

/// A time as the page writes it.
fn stamp(at: At) -> String {
    iso(at.secs())
}

#[cfg(test)]
mod tests {
    use super::{all, number_askers, unjudged, Answer, Who, Words, CREATED_AT, NO_HANDLE};
    use serde_json::{json, Value};
    use std::num::NonZeroU32;
    use tehas_ports::fake::{
        marker_text, BlueprintsOp, FakeSite, Fault, Faulty, Op, TicketsOp, World,
    };
    use tehas_ports::{
        Account, AccountId, AccountKind, Actor, Caller, Comment, CommentId, Got, Login, Marker,
        MarkerKind, Outcome, QuestionKind, Realm, Ref, Refusal, Scope, Site, TicketKey, Unread,
        Window,
    };

    fn marker(m: &Marker) -> String {
        marker_text(m)
    }

    /// Who counts where the settings list no account.
    fn nobody() -> &'static Who {
        static NOBODY: std::sync::OnceLock<Who> = std::sync::OnceLock::new();
        NOBODY.get_or_init(|| Who::new(std::path::Path::new("/nowhere"), &[], "", ""))
    }

    fn words() -> Words<'static> {
        Words {
            marker: &marker,
            who: nobody(),
        }
    }

    /// The comment of a case-world by the spec: its id, when the world has
    /// held one comment alone.
    fn only_id() -> CommentId {
        CommentId::new("comment-1")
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

    fn read(world: &World, n: u64) -> Nodes {
        let site = FakeSite::new(world);
        let (by, caller) = (Actor::Ours(Scope::Full), Caller::new("test"));
        let mut tickets = site.tickets(&by, caller).unwrap();
        let mut blueprints = site.blueprints(&by, caller).unwrap();
        let mut answers = all(
            Some(tickets.as_mut()),
            Some(blueprints.as_mut()),
            &words(),
            &[n],
        );
        nodes(answers.pop().unwrap())
    }

    fn nodes(answer: Answer) -> Nodes {
        assert!(answer["failed"].is_null(), "{answer}");
        Nodes {
            items: answer["data"]["repository"]["issue"]["comments"]["nodes"]
                .as_array()
                .unwrap()
                .clone(),
        }
    }

    #[test]
    fn a_comment_reads_as_the_page_answered_it() {
        let world = World::new().ticket(7, |t| t.comment("alice", "plain text"));
        let at = tehas_core::time::iso(world.now().secs());
        let ns = read(&world, 7);
        assert_eq!(ns.len(), 1);
        assert_eq!(ns[0]["author"]["login"], "alice");
        assert_eq!(ns[0]["body"], "plain text");
        assert_eq!(ns[0][CREATED_AT], json!(at));
        assert_eq!(ns[0]["lastEditedAt"], json!(null));
        assert_eq!(ns[0]["editor"], json!(null));
        // No read of comments carries a history.
        assert!(ns[0].get("userContentEdits").is_none(), "{ns:?}");
        let site = FakeSite::new(&world);
        let (by, caller) = (Actor::Ours(Scope::Full), Caller::new("test"));
        let mut tickets = site.tickets(&by, caller).unwrap();
        let mut blueprints = site.blueprints(&by, caller).unwrap();
        let u = nodes(unjudged(
            Some(tickets.as_mut()),
            Some(blueprints.as_mut()),
            &words(),
            7,
        ));
        assert!(u[0].get("userContentEdits").is_none(), "{u:?}");
    }

    #[test]
    fn our_markers_come_back_on_the_body_as_the_site_writes_them() {
        // The blocked marker opens the comment, the question's closes it,
        // as the factory writes the comments it asks: the rules read the
        // kind of a comment from its text, as they did from the page's.
        let world = World::new()
            .ticket(7, |t| {
                t.comment_marked(
                    "tehas-bot",
                    "Waiting.",
                    vec![Marker::Blocked {
                        by: vec![Ref::Here(TicketKey::Number(11.try_into().unwrap()))],
                    }],
                )
            })
            .ticket(8, |t| {
                t.comment_marked(
                    "tehas-bot",
                    "Tick one box.",
                    vec![Marker::Question {
                        kind: QuestionKind::Park,
                        blueprint: tehas_ports::BlueprintNo::new(8).unwrap(),
                        turn: NonZeroU32::new(1).unwrap(),
                    }],
                )
            });
        let ns = read(&world, 7);
        let blocked = marker(&Marker::Blocked {
            by: vec![Ref::Here(TicketKey::Number(11.try_into().unwrap()))],
        });
        assert_eq!(ns[0]["body"], format!("{blocked}\n\nWaiting."));
        let ns = read(&world, 8);
        let ask = marker(&Marker::Question {
            kind: QuestionKind::Park,
            blueprint: tehas_ports::BlueprintNo::new(8).unwrap(),
            turn: NonZeroU32::new(1).unwrap(),
        });
        assert_eq!(ns[0]["body"], format!("Tick one box.\n\n{ask}"));
    }

    /// The millwright's own question, `asked=` with its key alone, comes
    /// as a project's marker, which the site names no text for. The
    /// reader gives the rules the comment's words as they were read, so
    /// they stand as they did before that marker had a kind: no answer of
    /// the millwright's to the factory's question, and no ask to finish.
    /// Without the words as read only the text is left, the marker gone.
    #[test]
    fn a_comment_with_the_millwrights_question_keeps_its_words_and_answers_nothing() {
        let question = Marker::Project {
            name: tehas_ports::MarkName::new("industry:asked").unwrap(),
            key: Some(tehas_ports::MarkerKey::new("asked=no-park").unwrap()),
            fields: vec![("asked".into(), "no-park".into())],
        };
        // The millwright's word as its one owner here spells it.
        let finish = crate::finish::marker(7);
        let mark = finish.replace("issue=7 action=finish", "asked=no-park");
        assert_ne!(mark, finish, "the question's own field");
        let said = format!("{mark}\nWhich way?");
        let asked = tehas_core::question::question_marker("plan", 7, 1);
        let world = World::new().ticket(7, |t| {
            t.comment("tehas-bot", &asked)
                .comment_marked("mill", "Which way?", vec![question])
        });
        let site = FakeSite::new(&world);
        let mut blueprints = site
            .blueprints(&Actor::Ours(Scope::Full), Caller::new("test"))
            .unwrap();
        let no = tehas_ports::BlueprintNo::new(7).unwrap();
        let whole = blueprints.comments(no, super::NEWEST.into()).unwrap();
        let mut c = whole.into_items().remove(1);
        assert_eq!(c.markers.len(), 1, "the port's word of it: {c:?}");
        let unnamed = Words {
            who: nobody(),
            marker: &|_| String::new(),
        };
        assert_eq!(super::body(&c, &unnamed), "Which way?");
        c.raw = Some(said.clone());
        assert_eq!(super::body(&c, &unnamed), said);
        let mut nodes = read(&world, 7).items;
        nodes[1]["body"] = json!(said);
        let page = json!({"data": {"repository": {"issue": {"comments": {"nodes": nodes}}}}});
        let answer = crate::questions::answer(&page, "tehas-bot", None, &[], "", "mill").unwrap();
        assert_eq!(answer["asked"], json!(true), "the factory's question");
        assert_eq!(answer["millwright_reply"], json!(null), "{answer}");
        assert!(!said.starts_with(&finish));
    }

    /// The one comment of ticket 7, edited `times` times by `by`, read from a
    /// site that answers a comment's history with `fault`.
    fn edited(by: &str, times: u32, fault: Fault) -> Nodes {
        let world = World::new().ticket(7, |t| t.comment("tehas-bot", "Parked."));
        for _ in 0..times {
            world.edit_comment_elsewhere(&only_id(), "Parked. Edited.", by);
        }
        let site = Faulty::new(FakeSite::new(&world)).on(Op::Tickets(TicketsOp::NoteEdits), fault);
        let (by, caller) = (Actor::Ours(Scope::Full), Caller::new("test"));
        let mut tickets = site.tickets(&by, caller).unwrap();
        let mut blueprints = site.blueprints(&by, caller).unwrap();
        let got = all(
            Some(tickets.as_mut()),
            Some(blueprints.as_mut()),
            &words(),
            &[7],
        );
        nodes(got.into_iter().next().unwrap())
    }

    #[test]
    fn an_outside_edit_of_a_comment_names_its_editor_and_its_time() {
        let ns = edited("mallory", 1, Fault::Unreachable);
        assert_eq!(ns[0]["author"]["login"], "tehas-bot");
        assert_eq!(ns[0]["editor"]["login"], "mallory");
        assert!(ns[0]["lastEditedAt"].is_string(), "{ns:?}");
    }

    #[test]
    fn a_comment_edited_many_times_names_its_last_editor() {
        let ns = edited("mallory", 1001, Fault::Cut);
        assert_eq!(ns[0]["editor"]["login"], "mallory");
        assert!(ns[0]["lastEditedAt"].is_string(), "{ns:?}");
    }

    #[test]
    fn a_comment_reads_whole_whatever_its_history_answers() {
        for fault in [Fault::Cut, Fault::Inconsistent, Fault::TooLarge] {
            let ns = edited("tehas-bot", 1, fault);
            assert_eq!(ns[0]["editor"]["login"], "tehas-bot", "{fault:?}");
            assert!(ns[0]["lastEditedAt"].is_string(), "{ns:?}");
            assert!(ns[0].get("userContentEdits").is_none(), "{ns:?}");
        }
    }

    #[test]
    fn the_read_judges_the_hundred_the_old_one_asked() {
        // The old read asked `comments(last: 100)`; the new one asks the
        // port for the same hundred, as a tail window where the ticket
        // carries the notes (the adapter's `notes` tests pin the newest
        // alone, oldest first) and as the same bound where a site's
        // comments are only ever read whole, as a same-item world's are.
        // There a hundred stand and are judged; a hundred and one cut the
        // whole read, and the newest hundred are asked of the ticket's
        // tail, as the old read asked them. A cut says at least the bound
        // of comments are there, so an empty tail cannot be the none of a
        // quiet same-item ticket: the read fails closed, as a failed tail
        // read does.
        let world = |count: u64| {
            World::new().ticket(7, |t| {
                let mut t = t.comment("alice", "note 1");
                for i in 2..=count {
                    t = t.comment("alice", &format!("note {i}"));
                }
                t
            })
        };
        let ns = read(&world(100), 7);
        assert_eq!(ns.len(), 100);
        assert_eq!(ns[0]["body"], "note 1");
        assert_eq!(ns[99]["body"], "note 100", "the newest, last");
        let site = FakeSite::new(&world(101));
        let (by, caller) = (Actor::Ours(Scope::Full), Caller::new("test"));
        let mut tickets = site.tickets(&by, caller).unwrap();
        let mut blueprints = site.blueprints(&by, caller).unwrap();
        let a = all(
            Some(tickets.as_mut()),
            Some(blueprints.as_mut()),
            &words(),
            &[7],
        )
        .pop()
        .unwrap();
        assert_eq!(
            a["failed"],
            json!(true),
            "a tail that answers none after a cut fails closed: {a}"
        );
        assert_eq!(
            a["line"],
            json!(Outcome::Unread(Unread::Cut).line()),
            "the cut the empty tail cannot answer"
        );
        // Where the tail read fails too the read fails closed, and the
        // line is the notes read's own.
        let faulty = Faulty::new(FakeSite::new(&world(101)))
            .on(Op::Tickets(TicketsOp::Notes), Fault::Unreachable);
        let mut tickets = faulty.tickets(&by, caller).unwrap();
        let mut blueprints = faulty.blueprints(&by, caller).unwrap();
        let a = all(
            Some(tickets.as_mut()),
            Some(blueprints.as_mut()),
            &words(),
            &[7],
        )
        .pop()
        .unwrap();
        assert_eq!(a["failed"], json!(true), "a failed tail fails closed: {a}");
        assert_ne!(a["line"], json!(NO_HANDLE), "the notes read's own line");
    }

    /// Past the bound of the one whole read the newest hundred are still
    /// the answer, asked of the ticket's own tail window as the base read
    /// asked them. The fake's same-item worlds answer no notes, so this
    /// world says its tickets answer, as the site that wires both faces
    /// of one issue does.
    #[test]
    fn past_a_hundred_whole_comments_the_ticket_tail_answers_the_newest_hundred() {
        let world = World::new().same_item_notes().ticket(7, |t| {
            let mut t = t.text("asked.");
            for i in 1..=103 {
                t = t.comment("alice", &format!("note {i}"));
            }
            t
        });
        let ns = read(&world, 7);
        assert_eq!(ns.len(), 100, "the newest hundred of the ticket's notes");
        assert_eq!(ns[0]["body"], "note 4", "the oldest are the tail's to drop");
        assert_eq!(ns[99]["body"], "note 103", "the newest, last");
    }

    /// One account as GitHub names it: its login, its kind, its user number
    /// and its node id, the last two as a recorded answer of the site holds
    /// them for one app.
    type Named = (&'static str, AccountKind, &'static str, &'static str);
    const OURS: Named = (
        "acme-factory[bot]",
        AccountKind::Bot,
        "932",
        "BOT_kgDOAAADpA",
    );
    const OTHER: Named = ("other-app[bot]", AccountKind::Bot, "933", "BOT_kgDOAAADpQ");
    /// A person who took the factory's name.
    const PERSON: Named = (
        "acme-factory[bot]",
        AccountKind::Person,
        "934",
        "U_kgDOAAADpg",
    );

    fn account(who: Named, id: &str) -> Account {
        let mut a = Account::new(Realm::Tickets, Login::new(who.0), who.1);
        a.id = Some(AccountId::new(id));
        a
    }

    /// A hundred comments of a tail, each author by node id: `asker`'s park
    /// question of #7 and alice's answer the newest two, a note of the
    /// factory's among the others.
    fn tail(asker: Named) -> Vec<Comment> {
        let world = World::new().same_item_notes().ticket(7, |t| {
            let mut t = t;
            for i in 1..=100 {
                t = t.comment("alice", &format!("note {i}"));
            }
            t
        });
        let site = FakeSite::new(&world);
        let by = Actor::Ours(Scope::Full);
        let mut tickets = site.tickets(&by, Caller::new("test")).unwrap();
        let hundred = Window::Last(NonZeroU32::new(100).unwrap());
        let key = TicketKey::Number(std::num::NonZeroU64::new(7).unwrap());
        let mut items = tickets.notes(&key, hundred).unwrap().items;
        let alice = ("alice", AccountKind::Person, "5", "U_kgDOAAAABQ");
        for (i, c) in items.iter_mut().enumerate() {
            c.id = CommentId::new((4000 + i).to_string());
            c.author = Some(account(alice, alice.3));
        }
        items[40].author = Some(account(OURS, OURS.3));
        items[98].author = Some(account(asker, asker.3));
        let question = Marker::Question {
            kind: QuestionKind::Park,
            blueprint: tehas_ports::BlueprintNo::new(7).unwrap(),
            turn: NonZeroU32::new(1).unwrap(),
        };
        items[98].raw = Some(format!(
            "Tehas cycle stopped.\n\n- [ ] Retry from a clean start\n- [ ] Leave it parked\n\n{}",
            tehas_core::question::question_marker("park", 7, 1)
        ));
        items[98].markers = vec![question];
        items[99].raw = Some("retry".into());
        items
    }

    /// The one-comment read of the site: the same comment, its author by the
    /// user number.
    fn by_number(items: &[Comment], who: Named) -> impl Fn(&[CommentId]) -> Reads + '_ {
        move |ids| {
            (ids.iter())
                .map(|id| {
                    let mut c = items.iter().find(|c| c.id == *id).unwrap().clone();
                    c.author = Some(account(who, who.2));
                    (id.clone(), Ok(c))
                })
                .collect()
        }
    }
    type Reads = Vec<(CommentId, Got<Comment>)>;

    /// Whether the rules take comment 4098 as the question of the factory,
    /// whose user number on record is 932.
    fn asks(items: &[Comment]) -> bool {
        answered(items).0
    }

    /// Whether the rules find the question in the tail, and who answered it.
    fn answered(items: &[Comment]) -> (bool, String) {
        let (asked, by, _) = judged(items, "");
        (asked, by)
    }

    /// The same, and whether the millwright's answer counts.
    fn judged(items: &[Comment], millwright: &str) -> (bool, String, bool) {
        judged_as(items, millwright, nobody(), "alice")
    }

    /// The same for the listed login `allowed`, its accounts named by `who`.
    fn judged_as(
        items: &[Comment],
        millwright: &str,
        who: &Who,
        allowed: &str,
    ) -> (bool, String, bool) {
        let page: Vec<Value> = (items.iter())
            .map(|c| {
                json!({"databaseId": c.id.as_str().parse::<u64>().unwrap(),
                    "author": who.node(&c.author), "body": c.raw.clone().unwrap_or_default(),
                    (CREATED_AT): "2026-10-01T00:00:00Z",
                    "lastEditedAt": c.edited.map(super::stamp), "editor": who.editor(c)})
            })
            .collect();
        let allowed = [allowed.to_string()];
        let got = crate::questions::answer(
            &json!({"data": {"repository": {"issue": {"comments": {"nodes": page}}}}}),
            "acme-factory[bot]",
            Some(932),
            &allowed,
            "4098",
            millwright,
        );
        let got = got.unwrap();
        let by = got["tick"]["by"].as_str().unwrap_or("").to_string();
        let mill = !got["millwright_reply"].is_null();
        (got["asked"] != json!(false), by, mill)
    }

    #[test]
    fn past_a_hundred_comments_the_factorys_question_is_known_by_its_user_number() {
        let before = tail(OURS);
        assert!(!asks(&before), "the node id is no user number");
        let mut items = before.clone();
        let mut calls = Vec::new();
        number_askers(&mut items, nobody(), |ids| {
            calls.push(ids.to_vec());
            by_number(&before, OURS)(ids)
        });
        assert_eq!(calls, [[CommentId::new("4098")]], "one comment, once");
        assert!(asks(&items));
        // The factory's other comment is known too, and nothing else moved.
        assert_eq!(items[40].author, items[98].author);
        for (i, (was, mut is)) in before.iter().zip(items).enumerate() {
            if i == 40 || i == 98 {
                is.author.clone_from(&was.author);
            }
            assert_eq!(*was, is, "comment {i}");
        }
    }

    #[test]
    fn past_a_hundred_comments_another_accounts_question_stays_another_accounts() {
        let before = tail(OTHER);
        let mut items = before.clone();
        number_askers(&mut items, nobody(), by_number(&before, OTHER));
        assert!(!asks(&items), "another app's");
        assert_eq!(items[40], before[40], "its number stands on its own alone");
        let mut items = tail(PERSON);
        number_askers(&mut items, nobody(), |_| {
            panic!("a person asks no question")
        });
        assert!(!asks(&items), "a person of the factory's name");
    }

    #[test]
    fn past_a_hundred_comments_an_edit_with_no_name_is_not_the_authors_word() {
        let alice = account(("alice", AccountKind::Person, "5", "U_kgDOAAAABQ"), "5");
        let after = |c: &Comment| super::At::new(c.created.secs() + 60);
        for (editor, moved, by) in [
            (None, false, "alice"),
            (Some(alice), true, "alice"),
            (None, true, ""),
        ] {
            let before = tail(OURS);
            let mut items = before.clone();
            items[99].edited = Some(if moved {
                after(&items[99])
            } else {
                items[99].created
            });
            items[99].editor = editor.clone();
            number_askers(&mut items, nobody(), by_number(&before, OURS));
            assert_eq!(answered(&items), (true, by.into()), "{editor:?} {moved}");
        }
    }

    #[test]
    fn past_a_hundred_comments_the_millwrights_answer_follows_the_same_rule() {
        let mill = account(("mill", AccountKind::Bot, "6", "BOT_kgDOAAAABg"), "6");
        for (editor, moved, counts) in [
            (None, 0, true),
            (Some(mill.clone()), 60, true),
            (Some(account(PERSON, PERSON.2)), 60, false),
            (None, 60, false),
        ] {
            let mut items = tail(OURS);
            items[98].author = Some(account(OURS, OURS.2));
            items[99].author = Some(mill.clone());
            items[99].raw = Some("<!-- tehas:millwright issue=7 action=answer -->\nretry".into());
            items[99].edited = Some(super::At::new(items[99].created.secs() + moved));
            items[99].editor = editor.clone();
            number_askers(&mut items, nobody(), |_| panic!("the number is there"));
            assert_eq!(judged(&items, "mill").2, counts, "{editor:?} {moved}");
        }
    }

    /// However the comments are read, an edit whose editor is not named is not
    /// the writer's own word, and a comment nobody edited, or its own writer
    /// with the name there, is as before.
    #[test]
    fn an_edit_by_nobody_named_is_no_word_of_the_writer_in_either_read() {
        let alice = || Account::new(Realm::CodeHost, Login::new("alice"), AccountKind::Person);
        // What the plugin gives for an editor the site does not name, and the
        // real account of that login.
        let ghost = || Account::new(Realm::CodeHost, Login::new("ghost"), AccountKind::Unknown);
        let mut real = ghost();
        real.id = Some(tehas_ports::AccountId::new("10137"));
        // Each mark alone is not enough to be nobody.
        let a_person = Account::new(Realm::CodeHost, Login::new("ghost"), AccountKind::Person);
        let a_stranger = Account::new(Realm::CodeHost, Login::new("mallory"), AccountKind::Unknown);
        for (editor, name, doubt) in [
            (None, None, None),
            (Some(Some(alice())), Some("alice"), None),
            (Some(None), Some(super::UNNAMED), Some("no-editor")),
            (Some(Some(ghost())), Some(super::UNNAMED), Some("no-editor")),
            (Some(Some(real)), Some("ghost"), None),
            (Some(Some(a_person)), Some("ghost"), None),
            (Some(Some(a_stranger)), Some("mallory"), None),
        ] {
            let world = World::new()
                .same_item_notes()
                .ticket(7, |t| t.comment("alice", "retry"));
            if let Some(editor) = &editor {
                world.set_now(tehas_ports::At::new(world.now().secs() + 60));
                world.edit_comment_as(&only_id(), "retry", editor.clone());
            }
            let site = FakeSite::new(&world);
            let (by, caller) = (Actor::Ours(Scope::Full), Caller::new("test"));
            for whole in [true, false] {
                let mut tickets = site.tickets(&by, caller).unwrap();
                let mut blueprints = site.blueprints(&by, caller).unwrap();
                let b = blueprints.as_mut();
                let b: Option<&mut dyn tehas_ports::Blueprints> = whole.then_some(b);
                let got = nodes(all(Some(tickets.as_mut()), b, &words(), &[7]).remove(0));
                let got = &got[0]["editor"];
                assert_eq!(got["login"].as_str(), name, "whole {whole}: {got}");
                assert_eq!(got["doubt"].as_str(), doubt, "whole {whole}: {got}");
                assert_eq!(got["claims"] == "alice", doubt.is_some(), "{got}");
            }
        }
    }

    /// The page says of an account with the millwright's bare name whether it is
    /// the app, so that a person of that name, listed and with their own id on
    /// record, does not answer as the millwright.
    #[test]
    fn a_listed_person_with_the_millwright_s_name_does_not_answer_as_the_app() {
        let d = tehas_core::testdir::TestDir::new("mill-person");
        let file = d.path().join(tehas_core::accounts::FILE);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "mill 5\nmill[bot] 6\n").unwrap();
        let people = ["mill".to_string()];
        let who = Who::new(d.path(), &people, "mill[bot]", "acme-factory[bot]");
        use tehas_core::question::{q_render, Kind};
        let question = q_render(Kind::Plan, 7, 1, &json!({"text": "Which?"}), "");
        let marked = format!("{}\nAdopt all.", crate::questions::answer_mark(7));
        for (kind, id, mills) in [
            (AccountKind::Person, "5", false),
            (AccountKind::Bot, "6", true),
        ] {
            let by = account(("mill", kind, "", ""), id);
            let node = json!(who.node(&Some(by)));
            assert!(node["doubt"].is_null(), "{node}");
            let page = json!({"data": {"repository": {"issue": {"comments": {"nodes": [
                {"databaseId": 1, "author": {"login": "acme-factory", "databaseId": 932}, "body": question},
                {"databaseId": 2, "author": node, "body": marked},
            ]}}}}});
            let bot = "acme-factory[bot]";
            let got = crate::questions::answer(&page, bot, Some(932), &people, "1", "mill");
            let got = got.unwrap();
            assert_eq!(!got["millwright_reply"].is_null(), mills, "{got}");
        }
    }

    /// Where the record of the ids cannot be read, nobody listed counts.
    #[test]
    fn a_record_that_cannot_be_read_counts_nobody() {
        let d = tehas_core::testdir::TestDir::new("unreadable-ids");
        std::fs::create_dir_all(d.path().join(tehas_core::accounts::FILE)).unwrap();
        let who = Who::new(d.path(), &["alice".to_string()], "", "acme-factory[bot]");
        for (login, doubt) in [("alice", Some("unreadable")), ("mallory", None)] {
            let by = account((login, AccountKind::Person, "", ""), "5");
            let node = json!(who.node(&Some(by)));
            assert_eq!(node["doubt"].as_str(), doubt, "{node}");
            assert_eq!(node["login"] == login, doubt.is_none(), "{node}");
        }
    }

    /// The tail of an adapter that names an account by its node id alone: the
    /// newest comment of a listed login is read by itself for the number, and
    /// one it does not give stays doubted, never taken as a match.
    #[test]
    fn past_a_hundred_comments_a_listed_login_counts_by_its_user_number() {
        let d = tehas_core::testdir::TestDir::new("listed-tail");
        let file = d.path().join(tehas_core::accounts::FILE);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "alice 5\n").unwrap();
        let who = Who::new(d.path(), &["alice".to_string()], "", "acme-factory[bot]");
        let alice = |id: &str| account(("alice", AccountKind::Person, "", ""), id);
        for (number, doubt) in [
            ("5", None),
            ("6", Some("other-id")),
            ("U_kgDOAAAABQ", Some("no-id")),
        ] {
            let before = tail(OURS);
            let mut items = before.clone();
            let mut calls = Vec::new();
            number_askers(&mut items, &who, |ids| {
                calls.extend(ids.to_vec());
                (ids.iter())
                    .map(|id| {
                        let mut c = before.iter().find(|c| c.id == *id).unwrap().clone();
                        c.author = match c.id.as_str() {
                            "4098" => Some(account(OURS, OURS.2)),
                            _ => Some(alice(number)),
                        };
                        (id.clone(), Ok(c))
                    })
                    .collect()
            });
            // One read for the factory's question and one for all of alice's.
            assert_eq!(calls.len(), 2, "{calls:?}");
            assert!(calls.contains(&CommentId::new("4099")), "{calls:?}");
            for i in [0, 50, 99] {
                let node = json!(who.node(&items[i].author));
                assert_eq!(node["doubt"].as_str(), doubt, "{i}: {node}");
                assert_eq!(node["login"] == "alice", doubt.is_none(), "{node}");
            }
        }
    }

    /// The pinned component names the writer of a comment in the tail by the
    /// user's number (`the_published_component_tells_an_app_from_a_person_of_its_name`
    /// holds it to these accounts). So a listed login with the number on record
    /// counts there and the same login with another does not, and no comment is
    /// read alone to tell the two apart.
    #[test]
    fn past_a_hundred_comments_the_number_the_component_gives_says_whose_word_it_is() {
        const AUTHORS: &str =
            include_str!("../../../adapter/tests/fixtures/app-and-person-authors.json");
        let told: Vec<Account> = serde_json::from_str(AUTHORS).unwrap();
        let person = told.iter().find(|a| a.kind == AccountKind::Person).unwrap();
        for (on_record, doubt) in [("9202", None), ("9203", Some("other-id"))] {
            let d = tehas_core::testdir::TestDir::new("tail-numbers");
            let file = d.path().join(tehas_core::accounts::FILE);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, format!("mill {on_record}\n")).unwrap();
            let who = Who::new(d.path(), &["mill".to_string()], "", "acme-factory[bot]");
            let mut items = tail(OURS);
            items[98].author = Some(account(OURS, OURS.2));
            items[99].author = Some(person.clone());
            number_askers(&mut items, &who, |_| panic!("the number is there"));
            let node = json!(who.node(&items[99].author));
            assert_eq!(node["doubt"].as_str(), doubt, "{on_record}: {node}");
            let (asked, by, _) = judged_as(&items, "", &who, "mill");
            assert!(asked, "{on_record}");
            assert_eq!(by == "mill", doubt.is_none(), "{on_record}: {by}");
        }
    }

    #[test]
    fn a_question_that_cannot_be_read_alone_leaves_the_tail_as_it_was() {
        let before = tail(OURS);
        for why in [Unread::TooLarge, Unread::Cut, Unread::Inconsistent] {
            let mut items = before.clone();
            number_askers(&mut items, nobody(), |ids| {
                vec![(ids[0].clone(), Err(Outcome::Unread(why)))]
            });
            assert_eq!(items, before);
        }
        let mut items = before.clone();
        number_askers(&mut items, nobody(), |_| Vec::new());
        assert_eq!(items, before, "no answer");
        number_askers(&mut items, nobody(), |ids| {
            vec![(ids[0].clone(), Ok(before[98].clone()))]
        });
        assert_eq!(items, before, "no number either");
        // A tail that names the number, or holds no question, asks nothing.
        items[98].author = Some(account(OURS, OURS.2));
        number_askers(&mut items, nobody(), |_| panic!("the number is there"));
        items[98] = before[97].clone();
        number_askers(&mut items, nobody(), |_| panic!("no question is there"));
    }

    #[test]
    fn a_poll_without_the_handle_reads_nothing_and_fails_closed() {
        let a = all(None, None, &words(), &[7, 8]);
        assert_eq!(a.len(), 2);
        for v in a {
            assert_eq!(v["failed"], json!(true), "{v}");
            assert_eq!(v["line"], json!(NO_HANDLE));
        }
        assert_eq!(unjudged(None, None, &words(), 7)["failed"], json!(true));
    }

    /// The item's comments are the blueprint's where ticket and blueprint
    /// are one item, and the read asks the ticket for none: the port says
    /// the ticket answers no notes there, so the read goes to the blueprint
    /// first and the notes are never asked. The old read asked the ticket
    /// first and, answered empty, paid for the blueprint beside it: two
    /// reads of the one item for the issue that had no comments at all.
    #[test]
    fn a_same_item_issue_is_answered_by_the_blueprint_alone() {
        let world = World::new().ticket(7, |t| t.comment("alice", "one").comment("bob", "two"));
        let faulty = Faulty::new(FakeSite::new(&world))
            .on(Op::Tickets(TicketsOp::Notes), Fault::Unreachable);
        let (by, caller) = (Actor::Ours(Scope::Full), Caller::new("test"));
        let mut tickets = faulty.tickets(&by, caller).unwrap();
        let mut blueprints = faulty.blueprints(&by, caller).unwrap();
        let ns = nodes(
            all(
                Some(tickets.as_mut()),
                Some(blueprints.as_mut()),
                &words(),
                &[7],
            )
            .pop()
            .unwrap(),
        );
        assert_eq!(ns.len(), 2, "the blueprint answers them: {ns:?}");
        assert_eq!(ns[0]["body"], "one");
        assert_eq!(ns[1]["body"], "two");
    }

    /// The same of the issue that has no comments: the ticket is not asked,
    /// and the blueprint's emptiness is the answer. A faulted notes read
    /// says the read never paid it.
    #[test]
    fn an_issue_with_no_comments_never_asks_the_ticket() {
        let world = World::new().ticket(7, |t| t.text("asked."));
        let faulty = Faulty::new(FakeSite::new(&world))
            .on(Op::Tickets(TicketsOp::Notes), Fault::Unreachable);
        let (by, caller) = (Actor::Ours(Scope::Full), Caller::new("test"));
        let mut tickets = faulty.tickets(&by, caller).unwrap();
        let mut blueprints = faulty.blueprints(&by, caller).unwrap();
        let ns = nodes(
            all(
                Some(tickets.as_mut()),
                Some(blueprints.as_mut()),
                &words(),
                &[7],
            )
            .pop()
            .unwrap(),
        );
        assert!(ns.is_empty(), "the blueprint's none is the answer: {ns:?}");
    }

    /// A site whose tickets answer no notes at all, refusing the read as
    /// unsupported, is answered from the blueprint where the item is one:
    /// it answers instead of failing the poll, as the port's word on the
    /// one item's comments asks.
    #[test]
    fn a_ticket_refused_as_unsupported_reads_the_blueprint() {
        let world = World::new().ticket(7, |t| t.comment("alice", "here"));
        let faulty = Faulty::new(FakeSite::new(&world)).on(
            Op::Tickets(TicketsOp::Notes),
            Fault::Refused(Refusal::Unsupported),
        );
        let (by, caller) = (Actor::Ours(Scope::Full), Caller::new("test"));
        let mut tickets = faulty.tickets(&by, caller).unwrap();
        let mut blueprints = faulty.blueprints(&by, caller).unwrap();
        let ns = nodes(
            all(
                Some(tickets.as_mut()),
                Some(blueprints.as_mut()),
                &words(),
                &[7],
            )
            .pop()
            .unwrap(),
        );
        assert_eq!(ns.len(), 1, "the blueprint answers the refused ticket");
        assert_eq!(ns[0]["body"], "here");
    }

    /// A ticket's own notes, where they are its own to answer, are the
    /// whole answer: none is none, and no blueprint is read beside them.
    /// The number names the item alone when no blueprints handle is wired.
    #[test]
    fn a_ticket_answered_empty_reads_no_blueprint() {
        let world = World::new().ticket(7, |t| t.text("no notes here"));
        let faulty = Faulty::new(FakeSite::new(&world))
            .on(Op::Blueprints(BlueprintsOp::Comments), Fault::Unreachable);
        let (by, caller) = (Actor::Ours(Scope::Full), Caller::new("test"));
        let mut tickets = faulty.tickets(&by, caller).unwrap();
        let ns = nodes(
            all(Some(tickets.as_mut()), None, &words(), &[7])
                .pop()
                .unwrap(),
        );
        assert!(ns.is_empty(), "none is the answer, not a failed read");
    }

    #[test]
    fn a_note_kind_the_site_cannot_name_holds_its_words() {
        // An unknown marker names no text: its words stay in the body the
        // port gave, and the read asks no line for it. The body holds the
        // note as the site wrote it; the read never parses the body, so
        // the words are the comment's own, in a form no site names.
        let note = "an <!-- unknown --> note";
        let world = World::new().ticket(7, |t| {
            t.comment_marked("alice", note, vec![Marker::Unknown])
        });
        let ns = read(&world, 7);
        assert_eq!(ns[0]["body"], note);
        let _ = MarkerKind::Park;
    }
}
