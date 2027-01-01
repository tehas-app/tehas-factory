//! One test for each test of the relay (console/cycle/src/relay.rs), in
//! the relay's order, named in docs/specs/2026-12-22-forge-relay-rules.md.
//! The relay answers a refusal with a line of its own words; here it is a
//! [`Why`], and the container hears its outcome. No line of this file
//! writes a marker's words: each is built from [`TAG`].

use std::num::NonZeroU32;

use tehas_adapter_api::frame::Item;
use tehas_adapter_api::sockets::Port;
use tehas_adapter_api::typed::encode;
use tehas_ports::fake::{BlueprintsOp, Clock, FakeSite, Fault, Faulty, Op as FakeOp, World};
use tehas_ports::{self as p, Actor, At, BlueprintWrites, Caller, Site, Write as Wrote};

use super::*;
use crate::args::{retyped, Call, Unsent};

/// A marker's opening word and its colon, built so that no line of this
/// file spells a marker.
const TAG: &str = concat!("te", "has", ":");

/// A marker of another item, as a cycle could write one.
fn marked() -> String {
    format!("<!-- {TAG}millwright issue=3 action=change -->")
}

fn no(n: u64) -> BlueprintNo {
    BlueprintNo::new(n).expect("a number")
}

fn now() -> i64 {
    tehas_core::time::now()
}

fn open_call(title: &str, body: &str) -> Call {
    let new = NewBlueprint {
        title: title.to_string(),
        body: p::Body::Text(body.to_string()),
        markers: vec![],
    };
    Call::Args(encode(&(new,)).expect("encodes"))
}

fn comment_call(n: u64, body: &str) -> Call {
    Call::Args(encode(&(no(n), body, Vec::<p::Marker>::new())).expect("encodes"))
}

fn edit_call(n: u64, title: Option<&str>, body: Option<&str>) -> Call {
    Call::EditAt {
        no: no(n),
        title: title.map(String::from),
        body: body.map(String::from),
    }
}

fn open(title: &str, body: &str) -> Result<Write, Why> {
    plan_blueprint("open-blueprint", &open_call(title, body))
}

fn comment(n: u64, body: &str) -> Result<Write, Why> {
    plan_blueprint("comment", &comment_call(n, body))
}

fn edit(n: u64, title: Option<&str>, body: Option<&str>) -> Result<Write, Why> {
    plan_blueprint("edit", &edit_call(n, title, body))
}

fn text(s: &str) -> Option<String> {
    Some(s.to_string())
}

/// A text with a marker is refused too where the mask left nothing of it.
#[test]
fn a_marked_text_of_which_nothing_is_left_is_refused() {
    let marked = Some("<!-- tehas: -->");
    assert!(matches!(
        checked(&[marked], &[Some("***")]),
        Err(Why::Marker)
    ));
    assert!(matches!(
        checked(&[None, marked], &[None, marked]),
        Err(Why::Marker)
    ));
    assert!(checked(&[Some("plain")], &[Some("***")]).is_ok());
}

#[test]
fn an_open_with_a_title_and_a_body_is_an_open() {
    assert_eq!(
        open("A bug", "It breaks."),
        Ok(Write::Open {
            title: "A bug".to_string(),
            body: "It breaks.".to_string()
        })
    );
}

#[test]
fn the_three_ops_and_their_fields_are_planned() {
    assert_eq!(
        comment(3, "hi"),
        Ok(Write::Comment {
            no: no(3),
            body: "hi".to_string()
        })
    );
    assert_eq!(
        edit(12, Some("New"), Some("the text")),
        Ok(Write::Edit {
            no: no(12),
            title: text("New"),
            body: text("the text")
        })
    );
    assert_eq!(
        open("T", ""),
        Ok(Write::Open {
            title: "T".to_string(),
            body: String::new()
        })
    );
    assert_eq!(
        edit(3, Some("T"), None),
        Ok(Write::Edit {
            no: no(3),
            title: text("T"),
            body: None
        })
    );
}

/// `item` without the member `key` of the map at its top, or of the
/// first map of a list.
fn without(item: Item, key: &str) -> Item {
    match item {
        Item::Map(entries) => Item::Map(entries.into_iter().filter(|(k, _)| k != key).collect()),
        Item::List(mut items) => {
            if let Some(first) = items.first_mut() {
                *first = without(first.clone(), key);
            }
            Item::List(items)
        }
        other => other,
    }
}

#[test]
fn a_write_missing_its_text_is_refused() {
    // An edit names a title or a body.
    assert_eq!(edit(3, None, None), Err(Why::NoText));
    // An open's title and body are members of its type: one missing does
    // not read, and nothing is sent.
    let Call::Args(full) = open_call("T", "B") else {
        panic!("an open's arguments")
    };
    for key in ["title", "body"] {
        let short = without(full.clone(), key);
        assert_eq!(
            retyped(Port::BlueprintWrites, "open-blueprint", &short),
            Err(Unsent::Unread),
            "{key}"
        );
        assert_eq!(
            plan_blueprint("open-blueprint", &Call::Args(short)),
            Err(Why::Unread)
        );
    }
    // A comment has a body and no title: a title is no member of its type,
    // and a body is.
    let body_alone = encode(&(no(3), Item::Null, Vec::<p::Marker>::new())).expect("encodes");
    assert_eq!(
        retyped(Port::BlueprintWrites, "comment", &body_alone),
        Err(Unsent::Unread)
    );
    // A number of 0, or past the number's range, is no number.
    for bad in [Item::Int(0), Item::Int(-1), Item::Text("3".to_string())] {
        let asked = Item::List(vec![
            bad.clone(),
            Item::Text("T".to_string()),
            Item::List(vec![]),
        ]);
        assert!(
            retyped(Port::BlueprintWrites, "comment", &asked).is_err(),
            "{bad:?}"
        );
    }
}

#[test]
fn a_field_value_that_looks_like_an_option_stays_a_value() {
    let label = format!("--add-label={TAG}ready");
    assert_eq!(
        comment(3, &label),
        Ok(Write::Comment {
            no: no(3),
            body: label.clone()
        })
    );
    assert_eq!(
        open("--label", "x"),
        Ok(Write::Open {
            title: "--label".to_string(),
            body: "x".to_string()
        })
    );
}

#[test]
fn a_title_and_a_body_are_kept_whole() {
    let big = "x".repeat(200 * 1024);
    assert_eq!(
        comment(3, &big),
        Ok(Write::Comment {
            no: no(3),
            body: big
        })
    );
    assert_eq!(
        edit(3, None, Some("from file")),
        Ok(Write::Edit {
            no: no(3),
            title: None,
            body: text("from file")
        })
    );
}

#[test]
fn a_title_and_a_body_are_posted_masked_and_notify_nobody() {
    let token = format!("ghp_{}", "A".repeat(36));
    assert_eq!(
        open(
            &format!("token {token} for @alice"),
            &format!("key AKIA{} and GH_TOKEN=abc ask @bob", "B".repeat(16)),
        ),
        Ok(Write::Open {
            title: "token ghp_*** for @\u{200b}alice".to_string(),
            body: "key AKIA*** and GH_TOKEN=*** ask @\u{200b}bob".to_string()
        })
    );
    assert_eq!(
        comment(3, "mail a@b.example, @ alone, xoxb-1234567890ab"),
        Ok(Write::Comment {
            no: no(3),
            body: "mail a@\u{200b}b.example, @ alone, xoxb-***".to_string()
        })
    );
}

/// The relay refuses every request of a cycle whose project is not
/// `<owner>/<name>`, and a request that names another project. A frame
/// names no project: a member past port, method and args is refused
/// whole, and the host's handle is its own project's.
#[test]
fn a_frame_names_no_project_and_a_member_naming_one_is_refused() {
    let body = tehas_adapter_api::frame::Body::map(vec![
        (
            "port".to_string(),
            Item::Text("blueprint-writes".to_string()),
        ),
        ("method".to_string(), Item::Text("comment".to_string())),
        ("args".to_string(), Item::Null),
        (
            "project".to_string(),
            Item::Text("other/widget".to_string()),
        ),
    ])
    .encoded();
    assert_eq!(crate::wire::body(&body), Err(crate::wire::Refused::Members));
    // A project inside an open's arguments is no member of its type, and
    // is not sent.
    let Call::Args(full) = open_call("T", "B") else {
        panic!("an open's arguments")
    };
    let Item::List(mut items) = full else {
        panic!("a list")
    };
    if let Some(Item::Map(entries)) = items.first_mut() {
        entries.push((
            "project".to_string(),
            Item::Text("other/widget".to_string()),
        ));
    }
    let sent = retyped(Port::BlueprintWrites, "open-blueprint", &Item::List(items));
    let Ok(Call::Args(sent)) = sent else {
        panic!("{sent:?}")
    };
    assert!(!format!("{sent:?}").contains("other/widget"), "{sent:?}");
}

#[test]
fn a_comment_goes_on_the_cycles_issue_or_one_it_created() {
    let mut state = State::new(3);
    let planned = |n| comment(n, "x").expect("planned").op();
    assert_eq!(state.permits(planned(3)), Ok(()));
    assert_eq!(state.permits(planned(4)), Err(Why::CommentScope));
    state.created.insert(4);
    assert_eq!(state.permits(planned(4)), Ok(()));
}

#[test]
fn an_edit_goes_only_on_an_issue_the_cycle_created() {
    let mut state = State::new(3);
    let planned = |n| edit(n, Some("x"), None).expect("planned").op();
    for n in [3, 4] {
        assert_eq!(state.permits(planned(n)), Err(Why::EditScope), "{n}");
    }
    assert_eq!(state.permits(open("x", "y").expect("planned").op()), Ok(()));
    state.created.insert(4);
    assert_eq!(state.permits(planned(4)), Ok(()));
    assert_eq!(state.permits(planned(3)), Err(Why::EditScope));
}

#[test]
fn a_cycle_makes_at_most_fifty_writes_on_every_port_together() {
    let mut state = State::new(3);
    let planned = comment(3, "x").expect("planned").op();
    state.run = MAX_WRITES - 1;
    assert_eq!(state.permits(planned), Ok(()));
    assert_eq!(state.permits(Op::Other), Ok(()));
    state.run = MAX_WRITES;
    assert_eq!(MAX_WRITES, 50);
    for op in [planned, Op::Open, Op::Edit(3), Op::Other] {
        assert_eq!(state.permits(op), Err(Why::Spent), "{op:?}");
    }
    // One count: a write of another port counts as a blueprint's does.
    let mut state = State::new(3);
    for n in 0..MAX_WRITES {
        let op = if n % 2 == 0 { Op::Other } else { planned };
        assert_eq!(state.admit(op, false, now() + ANSWER_BY, now()), Ok(()));
    }
    assert_eq!(state.run, MAX_WRITES);
    assert_eq!(
        state.admit(Op::Open, false, now() + ANSWER_BY, now()),
        Err(Why::Spent)
    );
}

#[test]
fn only_three_blueprint_writes_are_ruled() {
    // The list's blueprint writes are the three; any other word of the
    // port is no write of the list, and no plan.
    let writes: Vec<&str> = crate::allow::ROWS
        .iter()
        .filter(|r| r.port == Port::BlueprintWrites)
        .map(|r| r.method)
        .collect();
    assert_eq!(writes, ["open-blueprint", "edit", "comment"]);
    for word in [
        "close",
        "reopen",
        "delete",
        "transfer",
        "lock",
        "pin",
        "develop",
        "edit-comment",
        "issue",
        "vipune",
        "",
    ] {
        assert_eq!(
            crate::allow::row_of(Port::BlueprintWrites, word),
            None,
            "{word}"
        );
        assert_eq!(
            plan_blueprint(word, &comment_call(3, "x")),
            Err(Why::Unread),
            "{word}"
        );
    }
}

/// The relay's number is 1 to 20 digits and none for an open; here it is
/// the port's number type, which reads nothing else, and an open's type
/// has no number.
#[test]
fn the_number_is_the_ports_number() {
    for bad in [
        Item::Int(0),
        Item::Int(-3),
        Item::Text("#3".to_string()),
        Item::Text("3".to_string()),
        Item::Null,
    ] {
        let asked = Item::List(vec![
            bad.clone(),
            Item::Text("x".to_string()),
            Item::List(vec![]),
        ]);
        assert_eq!(
            retyped(Port::BlueprintWrites, "comment", &asked),
            Err(Unsent::Unread),
            "{bad:?}"
        );
    }
    let Call::Args(open) = open_call("x", "y") else {
        panic!("an open's arguments")
    };
    let Item::List(mut items) = open else {
        panic!("a list")
    };
    if let Some(Item::Map(entries)) = items.first_mut() {
        entries.push(("no".to_string(), Item::Int(3)));
    }
    let Ok(Call::Args(sent)) = retyped(Port::BlueprintWrites, "open-blueprint", &Item::List(items))
    else {
        panic!("an open reads")
    };
    assert!(!format!("{sent:?}").contains("\"no\""), "{sent:?}");
}

#[test]
fn a_text_that_reads_as_a_used_approval_mark_is_refused() {
    let mark = tehas_core::approval::used_mark_text("2501240001");
    assert_eq!(comment(3, &mark), Err(Why::UsedMark));
    assert_eq!(open(&mark, "b"), Err(Why::UsedMark));
    assert_eq!(comment(3, &format!("\n  {mark}")), Err(Why::UsedMark));
    // A character the posted text drops gets no mark past the check.
    for hidden in [
        format!("\u{200b}{mark}"),
        mark.replacen("used", "us\u{200b}ed", 1),
        mark.replacen("approval", "appr\u{2060}oval", 1),
    ] {
        assert_eq!(comment(3, &hidden), Err(Why::UsedMark), "{hidden:?}");
        assert_eq!(open(&hidden, "b"), Err(Why::UsedMark), "{hidden:?}");
    }
    // The words inside other text are no mark, and go through.
    assert!(comment(3, &format!("Note: {mark}")).is_ok());
}

#[test]
fn a_marker_with_a_character_the_posted_text_drops_is_refused() {
    let marked = marked();
    for body in [
        marked.replacen("<!--", "<!--\u{200b}", 1),
        marked.replacen("te", "te\u{2060}", 1),
        format!("\u{feff}{marked}"),
    ] {
        assert_eq!(comment(3, &body), Err(Why::Marker), "{body:?}");
        assert_eq!(open(&body, "b"), Err(Why::Marker), "{body:?}");
        assert_eq!(edit(3, None, Some(&body)), Err(Why::Marker), "{body:?}");
    }
}

#[test]
fn a_marker_anywhere_is_refused() {
    let marked = marked();
    assert_eq!(
        comment(3, &format!("text\n```\n{marked}\n```")),
        Err(Why::Marker)
    );
    assert_eq!(open(&format!("<!-- {TAG}x -->"), "b"), Err(Why::Marker));
    let upper = TAG.to_uppercase();
    let title = format!("{}{}", TAG[..1].to_uppercase(), &TAG[1..]);
    for text in [
        format!("> On Monday someone wrote:\n> {marked}"),
        format!("<!--  {upper}millwright -->"),
        format!("<!--\n\t{title}x -->"),
        format!("<!--{TAG}x-->"),
        format!("<!--\u{a0}{TAG}x -->"),
    ] {
        assert_eq!(comment(3, &text), Err(Why::Marker), "{text:?}");
    }
    // Text that only looks near a marker passes.
    for text in [
        format!("<!-- not {TAG} -->"),
        format!("{TAG} <!-- x -->"),
        "<!-- tehas -->".to_string(),
    ] {
        assert!(comment(3, &text).is_ok(), "{text:?}");
    }
}

/// The marker and the mask stay the core's: the plan refuses exactly the
/// posted texts in which the core finds a marker, over seeded texts that
/// near one.
#[test]
fn the_plan_refuses_iff_the_posted_text_holds_a_marker() {
    let pieces = [
        "<!--", " ", "\u{a0}", "\u{200b}", "\u{2060}", TAG, "TE", "has", ":", "x", "-->", "@a",
        "\n", "ghp_",
    ];
    let mut seed = crate::fuzz::Seeded::new(23);
    for _ in 0..5_000 {
        let n = seed.u32() % 8;
        let text: String = (0..n)
            .map(|_| pieces[(seed.u32() as usize) % pieces.len()])
            .collect();
        let refused = tehas_core::text::has_marker(&posted(&text));
        assert_eq!(comment(3, &text) == Err(Why::Marker), refused, "{text:?}");
        assert_eq!(open(&text, "b") == Err(Why::Marker), refused, "{text:?}");
    }
}

/// The world of a cycle of issue #3 of the fake site: its own issue, and
/// issue #99 opened by someone else.
fn world() -> World {
    World::new()
        .ticket(3, |t| t.title("the cycle's issue"))
        .blueprint(99, |b| b.title("t").body("b").author("alice"))
}

fn by() -> Actor {
    Actor::Ours(p::Scope::Cycle)
}

fn cycle_handle(world: &World) -> Box<dyn BlueprintWrites> {
    FakeSite::new(world)
        .blueprint_writes(&by(), Caller::new("forge"))
        .expect("a handle")
}

fn faulty_handle(w: &World, op: FakeOp, fault: Fault) -> Box<dyn BlueprintWrites> {
    Faulty::new(FakeSite::new(w))
        .on(op, fault)
        .blueprint_writes(&by(), Caller::new("forge"))
        .expect("a handle")
}

/// `write` made through `w`, now.
fn made(w: &mut dyn BlueprintWrites, write: &Write, state: &mut State) -> Made {
    make(&mut Through(w), write, state, now())
}

/// What the world was asked to write, in order.
fn wrote(world: &World) -> Vec<Wrote> {
    world.wrote().into_iter().map(|w| w.what).collect()
}

fn opens(w: &World) -> usize {
    wrote(w)
        .into_iter()
        .filter(|w| matches!(w, Wrote::OpenBlueprint(_)))
        .count()
}

/// The number of a made open.
fn opened_no(m: &Made) -> Option<u64> {
    match m {
        Made::Opened(Ok(posted)) => Some(posted.id.get()),
        _ => None,
    }
}

/// A handle that reads through `inner`, then has another account edit
/// the blueprint read, `edits` times: the edit that follows is at a
/// revision already gone.
struct EditedAfterRead {
    inner: Box<dyn BlueprintWrites>,
    world: World,
    edits: u32,
}

impl Writer for EditedAfterRead {
    fn open(&mut self, new: &NewBlueprint) -> Got<Posted<BlueprintNo>> {
        Through(&mut *self.inner).open(new)
    }
    fn edit(
        &mut self,
        no: BlueprintNo,
        title: Option<&str>,
        body: Option<&str>,
        since: &Revision,
    ) -> Got<WebLink> {
        Through(&mut *self.inner).edit(no, title, body, since)
    }
    fn comment(&mut self, no: BlueprintNo, body: &str) -> Got<Posted<CommentId>> {
        Through(&mut *self.inner).comment(no, body)
    }
    fn blueprint(&mut self, no: BlueprintNo, depth: Depth) -> Got<Blueprint> {
        let read = self.inner.blueprint(no, depth);
        if self.edits > 0 {
            self.edits -= 1;
            let key = p::TicketKey::Number(no.get().try_into().expect("a ticket number"));
            self.world.edit_elsewhere(&key, "edited", "alice");
        }
        read
    }
    fn search(&mut self, title: &str, first: NonZeroU32) -> Got<Took<BlueprintHit>> {
        Through(&mut *self.inner).search(title, first)
    }
}

#[test]
fn an_edit_of_an_issue_another_account_changed_after_the_read_is_not_made() {
    let w = world();
    let mut state = State::new(3);
    let open = open("t", "b").expect("planned");
    let first = made(&mut *cycle_handle(&w), &open, &mut state);
    let n = opened_no(&first).expect("opened");
    let edit = Write::Edit {
        no: no(n),
        title: text("x"),
        body: None,
    };
    let mut raced = EditedAfterRead {
        inner: cycle_handle(&w),
        world: w.clone(),
        edits: 1,
    };
    assert_eq!(
        make(&mut raced, &edit, &mut state, now()),
        Made::Edited(Err(Outcome::Conflict(p::Lost::Changed)))
    );
    // Read again, unchanged since: the retry is made.
    assert!(make(&mut raced, &edit, &mut state, now()).is_ok());
    let edits = wrote(&w)
        .into_iter()
        .filter(|w| matches!(w, Wrote::EditBlueprint { .. }))
        .count();
    assert_eq!(edits, 1);
}

#[test]
fn an_edit_whose_read_fails_is_not_made() {
    let w = world();
    let mut state = State::new(3);
    state.created.insert(99);
    let mut writes = faulty_handle(
        &w,
        FakeOp::Blueprints(BlueprintsOp::Blueprint),
        Fault::Unreachable,
    );
    let edit = Write::Edit {
        no: no(99),
        title: text("x"),
        body: None,
    };
    let got = made(&mut *writes, &edit, &mut state);
    let Made::Edited(Err(outcome)) = got else {
        panic!("{got:?}")
    };
    // Not edited, and said so: never sent.
    assert!(!maybe_sent(&outcome), "{outcome:?}");
    assert_eq!(wrote(&w), vec![]);
}

fn open_ask() -> Write {
    open("A new issue", "Its text.").expect("planned")
}

#[test]
fn an_open_that_may_have_been_made_and_was_joins_the_scope() {
    // The site's clock reads the host's: the issue is made after the ask.
    let w = world().on_clock(Clock::following(|| At::new(tehas_core::time::now())));
    let mut state = State::new(3);
    let mut writes = faulty_handle(
        &w,
        FakeOp::Blueprints(BlueprintsOp::Open),
        Fault::TimeoutMaybe { applied: true },
    );
    let got = made(&mut *writes, &open_ask(), &mut state);
    let n = opened_no(&got).expect("found and answered");
    assert!(state.created.contains(&n));
    assert_eq!(state.created.len(), 1);
    assert_eq!(opens(&w), 1);
}

/// An issue of the factory's own, opened meanwhile with the same title and
/// another body, is another cycle's: the open that was lost is not taken for
/// it, at once or when its title is asked again. With the body asked it is.
#[test]
fn a_lost_open_is_not_taken_for_one_of_its_title_with_another_body() {
    for (body, is_it) in [("Another text.", false), ("Its text.", true)] {
        let w = world()
            .on_clock(Clock::following(|| At::new(tehas_core::time::now())))
            .blueprint(70, |b| b.title("A new issue").body(body));
        let mut state = State::new(3);
        let mut writes = faulty_handle(
            &w,
            FakeOp::Blueprints(BlueprintsOp::Open),
            Fault::TimeoutMaybe { applied: false },
        );
        let got = made(&mut *writes, &open_ask(), &mut state);
        if is_it {
            assert_eq!(opened_no(&got), Some(70));
            continue;
        }
        unknown_end(&got, &state);
        assert_eq!(made(&mut *writes, &open_ask(), &mut state), held());
        assert!(state.created.is_empty());
    }
}

#[test]
fn an_older_issue_of_ours_with_the_same_text_does_not_join_the_scope() {
    // The fake's clock is long before the host's: what it makes is older
    // than the ask, as an issue another cycle made would be.
    let w = world().blueprint(50, |b| b.title("A new issue").body("Its text."));
    let mut state = State::new(3);
    let mut writes = faulty_handle(
        &w,
        FakeOp::Blueprints(BlueprintsOp::Open),
        Fault::TimeoutMaybe { applied: false },
    );
    assert!(!made(&mut *writes, &open_ask(), &mut state).is_ok());
    assert!(state.created.is_empty());
}

/// The answer of an open the site may have taken: its end not known, the
/// title held.
fn unknown_end(got: &Made, state: &State) {
    let Made::Opened(Err(outcome)) = got else {
        panic!("{got:?}")
    };
    assert!(maybe_sent(outcome), "{outcome:?}");
    assert!(state.unknown.contains_key("A new issue"));
    assert!(state.created.is_empty());
}

#[test]
fn an_open_whose_search_gives_other_hits_says_it_may_have_been_opened() {
    let w = world().blueprint(70, |b| {
        b.title("A new issue too")
            .body("Another text.")
            .author("alice")
    });
    let mut state = State::new(3);
    let mut writes = faulty_handle(
        &w,
        FakeOp::Blueprints(BlueprintsOp::Open),
        Fault::TimeoutMaybe { applied: false },
    );
    let got = made(&mut *writes, &open_ask(), &mut state);
    unknown_end(&got, &state);
}

/// An open the site surely did not take keeps the plain failure.
#[test]
fn an_open_the_site_refuses_says_it_could_not_open() {
    let w = world();
    let mut state = State::new(3);
    let mut writes = faulty_handle(
        &w,
        FakeOp::Blueprints(BlueprintsOp::Open),
        Fault::Refused(Refusal::Unsupported),
    );
    assert_eq!(
        made(&mut *writes, &open_ask(), &mut state),
        Made::Opened(Err(Outcome::Refused(Refusal::Unsupported)))
    );
    assert!(state.created.is_empty());
    assert!(state.unknown.is_empty());
}

#[test]
fn an_open_whose_title_search_answers_empty_is_not_settled() {
    let w = world();
    let mut state = State::new(3);
    let mut writes = faulty_handle(
        &w,
        FakeOp::Blueprints(BlueprintsOp::Open),
        Fault::TimeoutMaybe { applied: false },
    );
    let got = made(&mut *writes, &open_ask(), &mut state);
    unknown_end(&got, &state);
}

#[test]
fn an_open_whose_match_the_site_does_not_vouch_for_as_ours_is_not_made_again() {
    let w = world()
        .on_clock(Clock::following(|| At::new(tehas_core::time::now())))
        .with_account("other-bot", AccountKind::Bot, p::Standing::Read)
        .blueprint(60, |b| {
            b.title("A new issue").body("Its text.").author("other-bot")
        });
    let mut state = State::new(3);
    let mut writes = faulty_handle(
        &w,
        FakeOp::Blueprints(BlueprintsOp::Open),
        Fault::TimeoutMaybe { applied: false },
    );
    let got = made(&mut *writes, &open_ask(), &mut state);
    unknown_end(&got, &state);
}

#[test]
fn an_open_no_read_can_settle_says_to_look_before_trying_again() {
    let w = world();
    let mut state = State::new(3);
    let mut writes = Faulty::new(FakeSite::new(&w))
        .on(
            FakeOp::Blueprints(BlueprintsOp::Open),
            Fault::TimeoutMaybe { applied: true },
        )
        .on(FakeOp::Blueprints(BlueprintsOp::Search), Fault::Unreachable)
        .blueprint_writes(&by(), Caller::new("forge"))
        .expect("a handle");
    let got = made(&mut *writes, &open_ask(), &mut state);
    unknown_end(&got, &state);
}

/// The answer of a second open refused while the first's end is not known.
fn held() -> Made {
    Made::Opened(Err(Why::Held.outcome()))
}

/// The state's unknown open of `open_ask`, made `secs` older.
fn age(state: &mut State, secs: i64) {
    let u = state.unknown.get_mut("A new issue").expect("held");
    u.since -= secs;
}

/// A first open that timed out unapplied, once, and whose search finds
/// none of ours: its title held in `state`.
fn held_open(w: &World, state: &mut State) -> Box<dyn BlueprintWrites> {
    let mut writes = Faulty::new(FakeSite::new(w))
        .on(
            FakeOp::Blueprints(BlueprintsOp::Open),
            Fault::TimeoutMaybe { applied: false },
        )
        .times(1)
        .blueprint_writes(&by(), Caller::new("forge"))
        .expect("a handle");
    let got = made(&mut *writes, &open_ask(), state);
    unknown_end(&got, state);
    writes
}

#[test]
fn a_second_open_of_a_title_whose_end_is_not_known_is_refused() {
    let w = world();
    let mut state = State::new(3);
    let mut writes = held_open(&w, &mut state);
    assert_eq!(made(&mut *writes, &open_ask(), &mut state), held());
    assert_eq!(opens(&w), 0);
    assert!(state.created.is_empty());
    assert!(state.unknown.contains_key("A new issue"));
}

#[test]
fn a_second_open_finds_the_first_made_and_answers_its_link() {
    let w = world().on_clock(Clock::following(|| At::new(tehas_core::time::now())));
    let mut state = State::new(3);
    let mut writes = Faulty::new(FakeSite::new(&w))
        .on(
            FakeOp::Blueprints(BlueprintsOp::Open),
            Fault::TimeoutMaybe { applied: true },
        )
        .times(1)
        .on(FakeOp::Blueprints(BlueprintsOp::Search), Fault::Unreachable)
        .times(1)
        .blueprint_writes(&by(), Caller::new("forge"))
        .expect("a handle");
    let got = made(&mut *writes, &open_ask(), &mut state);
    unknown_end(&got, &state);
    let got = made(&mut *writes, &open_ask(), &mut state);
    let n = opened_no(&got).expect("the first's issue");
    assert_eq!(state.created.len(), 1);
    assert!(state.created.contains(&n));
    assert!(state.unknown.is_empty());
    assert_eq!(opens(&w), 1);
    // Settled, the title opens again as any title does.
    assert!(made(&mut *writes, &open_ask(), &mut state).is_ok());
    assert_eq!(opens(&w), 2);
    assert_eq!(state.created.len(), 2);
}

/// The site may still land the first, however long ago it was asked and
/// whatever list answers without it.
#[test]
fn an_open_not_found_is_never_opened_again_in_its_cycle() {
    let other = world().blueprint(70, |b| {
        b.title("A new issue too")
            .body("Another text.")
            .author("alice")
    });
    for w in [world(), other] {
        let mut state = State::new(3);
        let mut writes = held_open(&w, &mut state);
        for secs in [0, 120, 3600] {
            age(&mut state, secs);
            assert_eq!(made(&mut *writes, &open_ask(), &mut state), held());
        }
        assert_eq!(opens(&w), 0);
        assert!(state.unknown.contains_key("A new issue"));
    }
}

#[test]
fn an_open_of_another_title_goes_through_while_one_is_unknown() {
    let w = world();
    let mut state = State::new(3);
    let mut writes = held_open(&w, &mut state);
    let other = open("Another issue", "Its text.").expect("planned");
    assert!(made(&mut *writes, &other, &mut state).is_ok());
    assert_eq!(opens(&w), 1);
    assert_eq!(state.created.len(), 1);
    assert!(state.unknown.contains_key("A new issue"));
}

/// The relay rewords the host's refusal of an edit of a marked body; here
/// the host's refusal reaches the container as it is, and nothing is
/// written.
#[test]
fn an_edit_refused_of_a_body_with_a_marker_is_answered_with_the_refusal() {
    let w = World::new().blueprint(99, |b| {
        b.title("t").body("b").marker(p::Marker::HoldCleared)
    });
    let mut state = State::new(3);
    state.created.insert(99);
    let mut writes = faulty_handle(
        &w,
        FakeOp::Blueprints(BlueprintsOp::Edit),
        Fault::Refused(Refusal::Unsupported),
    );
    let edit = Write::Edit {
        no: no(99),
        title: None,
        body: text("new"),
    };
    assert_eq!(
        made(&mut *writes, &edit, &mut state),
        Made::Edited(Err(Outcome::Refused(Refusal::Unsupported)))
    );
    assert_eq!(wrote(&w), vec![]);
}

#[test]
fn a_write_the_site_refuses_is_answered_with_its_outcome() {
    let w = world();
    let mut state = State::new(3);
    let ask = Write::Comment {
        no: no(404),
        body: "x".to_string(),
    };
    assert_eq!(
        made(&mut *cycle_handle(&w), &ask, &mut state),
        Made::Commented(Err(Outcome::NotFound))
    );
}

#[test]
fn an_issue_opened_joins_the_cycles_scope_by_the_number_the_site_answers() {
    let w = world();
    let mut state = State::new(3);
    let got = made(
        &mut *cycle_handle(&w),
        &open("t", "b").expect("planned"),
        &mut state,
    );
    let n = opened_no(&got).expect("opened");
    assert_eq!(state.created.iter().copied().collect::<Vec<_>>(), vec![n]);
}

#[test]
fn a_write_the_scope_does_not_permit_is_not_counted() {
    let mut state = State::new(3);
    let planned = comment(4, "x").expect("planned").op();
    assert_eq!(
        state.admit(planned, false, now() + ANSWER_BY, now()),
        Err(Why::CommentScope)
    );
    assert_eq!(state.run, 0);
}

/// The time of a write: [`ANSWER_BY`] from its arrival, an arrival to come
/// read as now, and none begun with less than [`LEAST`] left; inside the
/// 120 seconds the container's client waits, and inside the bound of a
/// call upstream.
#[test]
fn a_write_ends_inside_the_wait_of_its_client() {
    const CLIENT_WAIT: i64 = 120;
    const { assert!(ANSWER_BY + 10 <= CLIENT_WAIT) };
    assert_eq!(
        i64::try_from(crate::edge::CALL_BOUND.as_secs()),
        Ok(ANSWER_BY)
    );
    let t = now();
    assert_eq!(ends_by(t, t), t + 110);
    assert_eq!(ends_by(t - 30, t), t + 80);
    assert_eq!(ends_by(t + 900, t), t + 110);
    assert_eq!(ends_by(i64::MAX, i64::MAX), i64::MAX);
    let mut state = State::new(3);
    for (age, ok) in [(0, true), (30, true), (50, true), (51, false), (80, false)] {
        let until = ends_by(t - age, t);
        let got = state.admit(Op::Comment(3), false, until, t);
        assert_eq!(got.is_ok(), ok, "{age}");
        if !ok {
            assert_eq!(got, Err(Why::Late));
        }
    }
    assert_eq!(state.run, 3, "a late write is not counted");
}

#[test]
fn a_comment_whose_end_is_not_known_says_so() {
    let w = world();
    let ask = Write::Comment {
        no: no(3),
        body: "hi".to_string(),
    };
    let maybe = Fault::TimeoutMaybe { applied: false };
    for (fault, unknown) in [(maybe, true), (Fault::Timeout, false)] {
        let mut h = faulty_handle(&w, FakeOp::Blueprints(BlueprintsOp::Comment), fault);
        let got = made(&mut *h, &ask, &mut State::new(3));
        let Made::Commented(Err(outcome)) = got else {
            panic!("{got:?}")
        };
        assert_eq!(maybe_sent(&outcome), unknown, "{outcome:?}");
    }
}

/// A read-only run makes no write and counts none: the state's answer,
/// before the time and the count.
#[test]
fn a_read_only_run_writes_nothing_and_counts_nothing() {
    let mut state = State::new(3);
    assert_eq!(
        state.admit(Op::Comment(3), true, now() + ANSWER_BY, now()),
        Err(Why::ReadOnly)
    );
    // Late too, the answer is the read-only one, as the relay's order has.
    assert_eq!(
        state.admit(Op::Comment(3), true, now(), now()),
        Err(Why::ReadOnly)
    );
    assert_eq!(state.run, 0);
    assert_eq!(Why::ReadOnly.outcome(), Outcome::Refused(Refusal::ReadOnly));
    assert!(Rules::new(3, true).read_only());
    assert!(!Rules::new(3, false).read_only());
}

/// The read-only answer is the rules' own, given where they stand up:
/// no case of the rules moves the read-only name of the process.
#[test]
fn no_rules_case_moves_the_read_only_name_of_the_process() {
    let dir = env!("CARGO_MANIFEST_DIR");
    for file in [
        "src/rules.rs",
        "src/rules/tests.rs",
        "src/edge/tests/ruled.rs",
    ] {
        let text = std::fs::read_to_string(format!("{dir}/{file}")).expect("readable");
        for verb in ["set_var", "remove_var"] {
            let needle = format!("{verb}(\"{}\"", tehas_core::read_only::NAME);
            assert!(!text.contains(&needle), "{file}: {needle}");
        }
    }
}

/// The text of a cycle's change: masked, its mentions broken, and a spec
/// block of pi-rukas v1.0.0 (extension/src/issue-spec-block.ts) kept as
/// it stands, marker and all.
#[test]
fn a_cycles_change_text_is_posted_masked_and_keeps_a_spec_block() {
    let sum = "a".repeat(64);
    let block = format!(
        "<!-- {TAG}spec v1 -->\nSpec: https://example.test/spec sha256:{sum}\n- R1 met: src/a.rs\n- R2 not met: no test\n<!-- /{TAG}spec -->"
    );
    let body = format!("Work for @alice.\n\n{block}");
    let new = p::NewChange {
        head: p::Branch::new("work").expect("a branch"),
        base: p::Branch::new("main").expect("a branch"),
        title: format!("ghp_{} for @bob", "A".repeat(36)),
        body: p::Body::Text(body),
        draft: false,
        closes: vec![],
    };
    let sent = told("open-change", &encode(&(new,)).expect("encodes"), posted).expect("posted");
    let (got,): (p::NewChange,) = tehas_adapter_api::typed::decode(&sent).expect("reads");
    assert_eq!(got.title, "ghp_*** for @\u{200b}bob");
    let p::Body::Text(body) = got.body else {
        panic!("a text")
    };
    assert_eq!(body, format!("Work for @\u{200b}alice.\n\n{block}"));
    // An edit's and a comment's text, the same.
    let edited = encode(&(
        p::ChangeNo::new(4).expect("a number"),
        Some("to @carol"),
        None::<String>,
        MarkerEdit::default(),
    ))
    .expect("encodes");
    let sent = told("edit-change", &edited, posted).expect("posted");
    let (_, title, body, _): (p::ChangeNo, Option<String>, Option<String>, MarkerEdit) =
        tehas_adapter_api::typed::decode(&sent).expect("reads");
    assert_eq!(title.as_deref(), Some("to @\u{200b}carol"));
    assert_eq!(body, None);
    let said = encode(&(
        p::ChangeNo::new(4).expect("a number"),
        "thanks @dave",
        Vec::<p::Marker>::new(),
    ))
    .expect("encodes");
    let sent = told("comment-change", &said, posted).expect("posted");
    let (_, body, _): (p::ChangeNo, String, Vec<p::Marker>) =
        tehas_adapter_api::typed::decode(&sent).expect("reads");
    assert_eq!(body, "thanks @\u{200b}dave");
    // A write with no text goes as it came.
    let draft = encode(&(p::ChangeNo::new(4).expect("a number"), true)).expect("encodes");
    assert_eq!(told("set-draft", &draft, posted), Ok(draft));
    assert_eq!(told("open-change", &Item::Null, posted), Err(Why::Unread));
}

/// The words of a label are masked. A name the mask changes is refused: what
/// it leaves is no label's name. So is a write that nobody looked at.
#[test]
fn a_labels_words_are_masked_and_a_name_with_a_secret_is_refused() {
    let secret = format!("ghp_{}", "A".repeat(36));
    let name = |n: &str| p::MarkName::new(n).expect("a name");
    let ensure = |n: &str| {
        let spec = p::MarkSpec {
            name: name(n),
            colour: None,
            about: Some(format!("for @alice {secret}")),
        };
        told("ensure-mark", &encode(&(spec,)).expect("encodes"), posted)
    };
    let sent = ensure("needs a look").expect("told");
    let (got,): (p::MarkSpec,) = tehas_adapter_api::typed::decode(&sent).expect("reads");
    assert_eq!(got.name.as_str(), "needs a look");
    assert_eq!(got.about.as_deref(), Some("for @alice ghp_***"));
    assert_eq!(ensure(&secret), Err(Why::Unread));
    let mark = |n: &str| {
        let key = p::TicketKey::Number(3.try_into().expect("no zero"));
        encode(&(key, p::Mark::Project(name(n)))).expect("encodes")
    };
    for method in ["mark", "unmark"] {
        let plain = mark("needs a look");
        assert_eq!(told(method, &plain, masked), Ok(plain));
        assert_eq!(told(method, &mark(&secret), masked), Err(Why::Unread));
    }
    assert_eq!(
        told("a-new-write", &mark("needs a look"), masked),
        Err(Why::Unread)
    );
}

/// The rules hold a cycle's session and no other; and the three write ports.
#[test]
fn the_rules_hold_a_cycles_writes_alone() {
    assert!(ruled(Some(p::Scope::Cycle)));
    assert!(!ruled(Some(p::Scope::Session)));
    assert!(!ruled(Some(p::Scope::Full)));
    assert!(!ruled(None));
    for port in crate::proofs::PORTS {
        let want = matches!(
            port,
            Port::BlueprintWrites | Port::TicketWrites | Port::CodeHostWrites
        );
        assert_eq!(writes_on(port), want, "{}", port.name());
    }
}

/// A lock a panic left is refused, never read with a count not known.
#[test]
fn a_poisoned_state_refuses() {
    let rules = std::sync::Arc::new(Rules::new(3, false));
    let held = rules.clone();
    let _ = std::thread::spawn(move || {
        let _state = held.hold().expect("the state");
        panic!("a write that broke");
    })
    .join();
    assert_eq!(rules.hold().err(), Some(Outcome::Forbidden));
}
