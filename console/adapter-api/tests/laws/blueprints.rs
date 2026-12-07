//! The ports' laws of the blueprints port, its reads and its writes, run
//! against a component: the probe answers the world's `blueprints` and
//! `blueprint-writes` resources from the ports' fakes, and the shim reads
//! them back as `tehas_ports::Blueprints` and `BlueprintWrites`. Each law
//! is the one `console/ports/tests/laws.rs` runs on the fake, unchanged,
//! with its fixtures. The write handle stands beside the read handle the
//! site opened for the same actor and caller, so a law that writes and
//! reads back proves the pairing too. `fetch` is a sink: the component
//! answers the request, and the shim sends it through the store's `http`
//! and writes the answer into the caller's writer.

use crate::probe::{self, Lie};
use tehas_adapter_api::bindings::tehas::adapter::http::Error as HttpError;
use tehas_adapter_api::bindings::tehas::adapter::outcome::Sent as WSent;
use tehas_ports::fake::{FakeSite, World, FACTORY, OPERATOR};
use tehas_ports::laws;
use tehas_ports::*;

const C: Caller = Caller::new("test.adapter.blueprints");

fn full() -> Actor {
    Actor::Ours(Scope::Full)
}

fn ok(law: laws::Law) {
    if let Err(e) = law {
        panic!("{}: {}", e.law, e.what);
    }
}

fn b(n: u32) -> Bound {
    Bound::new(n).unwrap()
}

fn bp(n: u64) -> BlueprintNo {
    BlueprintNo::new(n).unwrap()
}

fn cn(n: u64) -> ChangeNo {
    ChangeNo::new(n).unwrap()
}

/// Each law that reads an item runs in both setups.
fn both() -> [World; 2] {
    [World::same_item(), World::split()]
}

fn first_blueprint(w: &World) -> u64 {
    match w.key(1) {
        TicketKey::Number(_) => 1,
        TicketKey::Key(_) => 101,
    }
}

fn first_change(w: &World) -> u64 {
    match w.key(1) {
        TicketKey::Number(_) => 50,
        TicketKey::Key(_) => 501,
    }
}

type Adapter = tehas_adapter_api::Adapter<probe::Host>;

/// A blueprints read handle through the probe, over the fake of `w`.
fn reads(w: &World, lie: Lie) -> (Adapter, Box<dyn Blueprints + Send>) {
    let adapter = probe::adapter(FakeSite::new(w), lie);
    let h = adapter.blueprints(&full(), C).unwrap();
    (adapter, h)
}

/// A blueprints write handle through the probe, over the fake of `w`, as
/// `by`.
fn writes(w: &World, by: &Actor) -> (Adapter, Box<dyn BlueprintWrites + Send>) {
    let adapter = probe::adapter(FakeSite::new(w), Lie::None);
    let h = adapter.blueprint_writes(by, C).unwrap();
    (adapter, h)
}

#[test]
fn blueprints_a_changes_number_is_no_blueprint() {
    let w = World::same_item();
    let n = first_change(&w);
    let w = w
        .blueprint(1, |b| b.title("plan"))
        .change(n, "work", |c| c.title("a change"));
    let (_a, mut h) = reads(&w, Lie::None);
    ok(laws::blueprints::a_changes_number_is_no_blueprint(
        h.as_mut(),
        bp(n),
    ));
}

#[test]
fn blueprints_an_edit_moves_the_revision() {
    for w in both() {
        let no = first_blueprint(&w);
        let w = w.blueprint(no, |b| b.title("a plan").body("Do it."));
        let (_a, mut h) = writes(&w, &full());
        ok(laws::blueprints::an_edit_moves_the_revision(
            h.as_mut(),
            bp(no),
        ));
    }
}

#[test]
fn blueprints_several_edits_are_each_ones() {
    for w in both() {
        let no = first_blueprint(&w);
        let w = w
            .blueprint(no, |b| b.title("a plan").body("Do it."))
            .blueprint(no + 1, |b| b.title("another").body("As is."));
        let (_a, mut h) = writes(&w, &full());
        for body in ["Do it now.", "Do it today."] {
            let rev = h.blueprint(bp(no), Depth::All).unwrap().revision;
            h.edit(bp(no), None, Some(body), &MarkerEdit::default(), &rev)
                .unwrap();
        }
        let edited = h.comment(bp(no), "first", &[]).unwrap().id;
        let plain = h.comment(bp(no), "second", &[]).unwrap().id;
        for body in ["first, edited", "first, edited again"] {
            let rev = h.comments_by_id(std::slice::from_ref(&edited))[0]
                .1
                .clone()
                .unwrap()
                .revision;
            h.edit_comment(&edited, body, &MarkerEdit::default(), &rev)
                .unwrap();
        }
        let one = b(1);
        assert_eq!(
            h.body_edits(bp(no), ALL_MAX).map(|e| e.into_items().len()),
            Ok(2)
        );
        assert_eq!(
            h.body_edits(bp(no), one).map(drop),
            Err(Outcome::Unread(Unread::Cut))
        );
        assert_eq!(
            h.comment_edits(&edited, one).map(drop),
            Err(Outcome::Unread(Unread::Cut))
        );
        let nos = [bp(no), bp(no + 1), bp(9999), bp(no)];
        let ids = [
            edited.clone(),
            plain,
            CommentId::new("no-such-comment"),
            edited,
        ];
        for bound in [ALL_MAX, one] {
            ok(laws::blueprints::several_edits_are_each_ones(
                h.as_mut(),
                &nos,
                &ids,
                bound,
            ));
        }
    }
}

#[test]
fn blueprints_an_attachment_has_a_link_and_a_pasted_one_no_name() {
    for w in both() {
        let no = first_blueprint(&w);
        let w = w.blueprint(no, |b| {
            b.attachment("plan.pdf", b"%PDF")
                .pasted(b"png")
                .attachment("notes.txt", b"n")
        });
        let (_a, mut h) = reads(&w, Lie::None);
        ok(
            laws::blueprints::an_attachment_has_a_link_and_a_pasted_one_no_name(
                h.as_mut(),
                bp(no),
                &["plan.pdf", "notes.txt"],
                1,
            ),
        );
    }
}

#[test]
fn blueprints_attachments_in_a_text_are_the_blueprints() {
    for w in both() {
        let no = first_blueprint(&w);
        let w = w.blueprint(no, |b| {
            b.body("The plan, with files.")
                .attachment("plan.pdf", b"%PDF")
                .pasted(b"png")
        });
        let (_a, mut h) = reads(&w, Lie::None);
        ok(laws::blueprints::attachments_in_a_text_are_the_blueprints(
            h.as_mut(),
            bp(no),
        ));
        // A link in an older text names the same file, with no request.
        let held = h.attachments(bp(no)).unwrap().into_items();
        let sent = w.sent();
        let quoted = format!("> approved with ({})", held[0].link.as_str());
        assert_eq!(h.attachments_in(&quoted), held[..1]);
        assert_eq!(w.sent(), sent);
    }
}

#[test]
fn blueprints_an_authors_relation_is_given() {
    for w in both() {
        let no = first_blueprint(&w);
        let change = first_change(&w);
        let w = w
            .relation("carol", Relation::Collaborator)
            .blueprint(no, |b| b.title("a plan").author("carol"))
            .change(change, "carols-work", |c| c.title("work").author("carol"));
        let adapter = probe::adapter(FakeSite::new(&w), Lie::None);
        let mut bl = adapter.blueprints(&full(), C).unwrap();
        let mut c = adapter.code_host(&full(), C).unwrap();
        ok(laws::blueprints::an_authors_relation_is_given(
            bl.as_mut(),
            bp(no),
            c.as_mut(),
            cn(change),
            Relation::Collaborator,
        ));
    }
}

#[test]
fn blueprints_only_its_own_comment_is_edited_at_every_standing() {
    let people = [
        ("bob", Some(Standing::Admin)),
        ("max", Some(Standing::Maintain)),
        ("wes", Some(Standing::Write)),
        ("tia", Some(Standing::Triage)),
        ("ned", None),
    ];
    let mut actors = vec![(Actor::Operator, OPERATOR)];
    for (login, _) in people {
        actors.push((Actor::Person(PersonKey::new(format!("{login}-key"))), login));
    }
    for (by, login) in &actors {
        for mut world in both() {
            let no = first_blueprint(&world);
            let mut impostor = world.account(FACTORY, Realm::CodeHost);
            impostor.id = Some(AccountId::new("id-factory-before"));
            impostor.kind = AccountKind::Bot;
            for (person, standing) in people {
                world = world.person(&format!("{person}-key"), person);
                if let Some(standing) = standing {
                    world = world.with_account(person, AccountKind::Person, standing);
                }
            }
            let world = world
                .with_account("helper", AccountKind::Bot, Standing::Write)
                .blueprint(no, |b| {
                    b.title("a plan")
                        .author("alice")
                        .comment(FACTORY, "the factory's")
                        .comment(login, "the handle's")
                        .comment("alice", "a person's")
                        .comment("helper", "another bot's")
                        .comment_as(impostor.clone(), "the factory's login's")
                });
            let adapter = probe::adapter(FakeSite::new(&world), Lie::None);
            let mut h = adapter.blueprint_writes(&full(), C).unwrap();
            let mut other = adapter.blueprint_writes(by, C).unwrap();
            let all = h.comments(bp(no), b(10)).unwrap().into_items();
            let id = |body: &str| all.iter().find(|c| c.body == body).unwrap().id.clone();
            let theirs = [
                id("the handle's"),
                id("a person's"),
                id("another bot's"),
                id("the factory's login's"),
            ];
            ok(laws::blueprints::only_its_own_comment_is_edited(
                h.as_mut(),
                other.as_mut(),
                bp(no),
                &id("the factory's"),
                &theirs,
            ));
            let edits: Vec<_> = world
                .wrote()
                .into_iter()
                .filter_map(|r| match r.what {
                    Write::EditComment { id, .. } => Some(id),
                    _ => None,
                })
                .collect();
            assert_eq!(
                edits,
                [id("the factory's")],
                "{login}: the factory's own comment alone is written"
            );
        }
    }
}

#[test]
fn cites_a_link_is_the_items_own() {
    for w in both() {
        let no = first_blueprint(&w);
        let change = first_change(&w);
        let w = w
            .ticket(1, |t| t.title("a ticket"))
            .blueprint(no, |b| b.title("a plan"))
            .change(change, "work", |c| c.title("work"));
        let adapter = probe::adapter(FakeSite::new(&w), Lie::None);
        let mut t = adapter.tickets(&full(), C).unwrap();
        let mut bl = adapter.blueprints(&full(), C).unwrap();
        let mut c = adapter.code_host(&full(), C).unwrap();
        ok(laws::cites::a_link_is_the_items_own(
            t.as_mut(),
            &w.key(1),
            bl.as_mut(),
            bp(no),
            c.as_mut(),
            cn(change),
            Ref::Elsewhere {
                project: ProjectName::new("other/project"),
                item: ItemName::new("other/project 3"),
            },
        ));
    }
}

fn park(no: u64) -> Marker {
    Marker::Park({
        let sha = Sha256::new("b".repeat(64)).unwrap();
        let mut park_marker = ParkMarker::new(bp(no), sha);
        park_marker.step = MarkerWord::new("build").unwrap();
        park_marker.kind = MarkerWord::new("tests").unwrap();
        park_marker
    })
}

/// An unreadable marker is kept across an edit through the write
/// resource, and a cited marker written through it reads back as text.
#[test]
fn markers_an_unreadable_marker_is_kept() {
    let unreadable = Marker::Unreadable {
        kind: MarkerKind::LastAttempt,
    };
    let w = World::split()
        .blueprint(101, |b| b.title("a"))
        .blueprint(111, |b| {
            b.marker(Marker::HoldCleared).marker(unreadable.clone())
        });
    let (_a, mut h) = writes(&w, &full());
    ok(laws::markers::an_unreadable_marker_is_kept(
        h.as_mut(),
        bp(111),
    ));
    for marker in [
        park(101),
        Marker::HoldCleared,
        Marker::Millwright(MillwrightMarker::new(bp(101), MillwrightAction::Finish)),
    ] {
        let typed = tehas_ports::fake::marker_text(&marker);
        ok(laws::markers::a_cited_marker_is_no_marker(
            h.as_mut(),
            bp(101),
            &marker,
            &typed,
        ));
    }
    // A body with no marker that reads is no fixture of the law.
    let w = World::split().blueprint(102, |b| b.marker(unreadable.clone()));
    let (_a, mut h) = writes(&w, &full());
    let e = laws::markers::an_unreadable_marker_is_kept(h.as_mut(), bp(102)).unwrap_err();
    assert!(e.what.contains("no marker that reads"), "{}", e.what);
}

#[test]
fn delta_blueprints_page_on() {
    for w in both() {
        let no = first_blueprint(&w);
        let w = w
            .blueprint(no, |b| b.comment("alice", "a").comment("bob", "b"))
            .blueprint(no + 1, |b| b.title("two"))
            .blueprint(no + 2, |b| b.title("three").comment("carol", "c"));
        let (_a, mut h) = reads(&w, Lie::None);
        for page in [1, 2] {
            ok(laws::delta::blueprints_page_on(h.as_mut(), None, b(page)));
        }
        let first = h.delta(None, b(1)).unwrap();
        assert!(first.more);
        ok(laws::delta::blueprints_page_on(
            h.as_mut(),
            Some(&first.next),
            b(1),
        ));
        // A page past the bound the host asked for is cut, never taken.
        let (_a, mut lying) = reads(&w, Lie::Page([3, 3]));
        assert_eq!(
            lying.delta(None, b(2)).map(drop),
            Err(Outcome::Unread(Unread::Cut))
        );
    }
}

/// A list read through the component holds no more than was asked.
#[test]
fn a_blueprints_list_is_held_to_what_was_asked() {
    let w = World::split().blueprint(101, |b| {
        b.title("a plan")
            .comment("alice", "a")
            .comment("bob", "b")
            .comment("carol", "c")
    });
    let fake = FakeSite::new(&w);
    probe::held_to_what_was_asked(
        "comments",
        |n| probe::of_whole(fake.blueprints(&full(), C).unwrap().comments(bp(101), b(n))),
        |n| probe::of_whole(reads(&w, Lie::Twice).1.comments(bp(101), b(n))),
    );
    let n32 = |n: u32| std::num::NonZeroU32::new(n).unwrap();
    probe::held_to_what_was_asked(
        "search",
        |n| {
            probe::of_took(fake.blueprints(&full(), C).unwrap().search(
                "plan",
                Within::Everything,
                None,
                n32(n),
            ))
        },
        |n| {
            probe::of_took(
                reads(&w, Lie::Twice)
                    .1
                    .search("plan", Within::Everything, None, n32(n)),
            )
        },
    );
}

/// What a blueprint with these files is, and each file's bytes.
fn with_files(w: World) -> (World, u64) {
    let no = first_blueprint(&w);
    let w = w.blueprint(no, |b| {
        b.attachment("plan.pdf", b"%PDF-1.7 the plan")
            .pasted(b"\x89PNG a picture")
    });
    (w, no)
}

/// The sink's round trip: the component answers the request for the
/// attachment, the shim sends it through the store's `http`, and the bytes
/// the caller's writer holds are the fake's own, each file's, at most
/// `limit` of them.
#[test]
fn fetch_crosses_as_a_request_the_host_sends() {
    for w in both() {
        let (w, no) = with_files(w);
        let fake = FakeSite::new(&w);
        let mut direct = fake.blueprints(&full(), C).unwrap();
        let (_a, mut h) = reads(&w, Lie::None);
        let files = h.attachments(bp(no)).unwrap().into_items();
        assert_eq!(files.len(), 2);
        for file in &files {
            let mut want = Vec::new();
            direct.fetch(&file.id, 1 << 20, &mut want).unwrap();
            assert!(!want.is_empty());
            let mut have = Vec::new();
            h.fetch(&file.id, 1 << 20, &mut have).unwrap();
            assert_eq!(have, want, "{:?}", file.id);
            // At the file's own length it is whole; one byte less is too
            // large, and nothing is written.
            let len = want.len() as u64;
            let mut exact = Vec::new();
            h.fetch(&file.id, len, &mut exact).unwrap();
            assert_eq!(exact, want);
            let mut short = Vec::new();
            assert_eq!(
                h.fetch(&file.id, len - 1, &mut short),
                Err(Outcome::Unread(Unread::TooLarge))
            );
            assert!(short.is_empty());
        }
        let mut none = Vec::new();
        assert_eq!(
            h.fetch(&AttachmentId::new("no-such-file"), 1 << 20, &mut none),
            Err(Outcome::NotFound),
            "the component's own refusal is its answer, and nothing is sent"
        );
        assert!(none.is_empty());
        // The write handle fetches through its reads.
        let (_a, mut wr) = writes(&w, &full());
        let mut have = Vec::new();
        wr.fetch(&files[0].id, 1 << 20, &mut have).unwrap();
        let mut want = Vec::new();
        direct.fetch(&files[0].id, 1 << 20, &mut want).unwrap();
        assert_eq!(have, want);
    }
}

/// The host holds the answer to the caller's limit, and reads the status
/// and the gate's error in the ports' words.
#[test]
fn a_sinks_answer_is_read_by_the_host() {
    let (w, no) = with_files(World::split());
    let id = {
        let (_a, mut h) = reads(&w, Lie::None);
        h.attachments(bp(no)).unwrap().into_items()[0].id.clone()
    };
    let fetch = |lie: Lie, limit: u64| {
        let (_a, mut h) = reads(&w, lie);
        let mut into = Vec::new();
        let answer = h.fetch(&id, limit, &mut into);
        (answer, into)
    };
    // The host's own answer of more than the limit is too large, written
    // nowhere, though the adapter was asked for no more.
    let (answer, into) = fetch(Lie::Sink(200, vec![7; 64]), 1 << 20);
    assert_eq!((answer, into), (Ok(()), vec![7; 64]));
    let (answer, into) = fetch(Lie::Sink(200, vec![7; 64]), 63);
    assert_eq!(answer, Err(Outcome::Unread(Unread::TooLarge)));
    assert!(into.is_empty());
    for (status, want) in [
        (404, Outcome::NotFound),
        (410, Outcome::NotFound),
        (401, Outcome::SignedOut),
        (403, Outcome::Forbidden),
        (
            503,
            Outcome::Unavailable {
                why: Passing::Server,
                sent: Sent::Maybe,
            },
        ),
        (302, Outcome::Unread(Unread::Malformed)),
    ] {
        let (answer, into) = fetch(Lie::Sink(status, b"no file".to_vec()), 1 << 20);
        assert_eq!(answer, Err(want), "{status}");
        assert!(into.is_empty(), "{status} wrote its body");
    }
    for (e, want) in [
        (
            HttpError::Timeout(WSent::Maybe),
            Outcome::Unavailable {
                why: Passing::Timeout,
                sent: Sent::Maybe,
            },
        ),
        (
            HttpError::Unavailable(WSent::No),
            Outcome::Unavailable {
                why: Passing::Unreachable,
                sent: Sent::No,
            },
        ),
        (HttpError::TooLarge, Outcome::Unread(Unread::TooLarge)),
        (HttpError::Cut, Outcome::Unread(Unread::Cut)),
        (HttpError::Spent, Outcome::Unread(Unread::Cut)),
    ] {
        let (answer, _) = fetch(Lie::SinkError(e), 1 << 20);
        assert_eq!(answer, Err(want), "{e:?}");
    }
    // A writer that will not take the bytes: what it holds is not whole.
    struct Full;
    impl std::io::Write for Full {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("full"))
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let (_a, mut h) = reads(&w, Lie::None);
    assert_eq!(
        h.fetch(&id, 1 << 20, &mut Full),
        Err(Outcome::Unread(Unread::Malformed))
    );
}

/// Past its view's deadline a fetch is not asked and not sent.
#[test]
fn a_fetch_past_its_deadline_sends_nothing() {
    let (w, no) = with_files(World::split());
    let adapter = probe::adapter(FakeSite::new(&w), Lie::Sink(200, b"bytes".to_vec()));
    let id = adapter
        .blueprints(&full(), C)
        .unwrap()
        .attachments(bp(no))
        .unwrap()
        .into_items()[0]
        .id
        .clone();
    let view = adapter.until(At::new(1));
    let mut h = view.blueprints(&full(), C).unwrap();
    let mut into = Vec::new();
    assert_eq!(
        h.fetch(&id, 1 << 20, &mut into),
        Err(Outcome::Unavailable {
            why: Passing::Timeout,
            sent: Sent::No,
        })
    );
    assert!(into.is_empty());
}
