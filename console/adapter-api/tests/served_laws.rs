//! The ports' laws through the socket (10.2, 10.6): a `Served` directory
//! answers from the ports' `FakeSite`, and the caller's `AdapterSite`
//! reaches it by the one path every program takes, `operator`. What the
//! fake answers directly, the socket answers whole: every typed argument
//! and answer crosses and comes back as the ports' own value.

use std::io::Read;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tehas_adapter_api::operator::{self, Unreached, SOCK_DIR};
use tehas_adapter_api::serve::Served;
use tehas_adapter_api::site::AdapterSite;
use tehas_adapter_api::sockets::Socket;
use tehas_ports::fake::{FakeSite, World};
use tehas_ports::laws;
use tehas_ports::*;

const C: Caller = Caller::new("test.served");

static NEXT: AtomicU32 = AtomicU32::new(0);

/// A directory of its own for one served site.
fn dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "srv-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::os::unix::fs::DirBuilderExt::mode(&mut std::fs::DirBuilder::new(), 0o700)
        .create(&dir)
        .expect("the laws may make a temporary directory");
    dir
}

/// The fake of `w`, served, and the caller's site of `socket` over it,
/// reached as a program reaches it: by the operator's name.
fn served(w: &World, socket: Socket) -> (Served, Arc<dyn Site>) {
    let served = Served::start(&dir(), Arc::new(FakeSite::new(w))).expect("the sockets bind");
    let given = served.dir().display().to_string();
    let site = operator::site_with(
        &|name| (name == SOCK_DIR).then(|| given.clone()),
        socket,
        Ok(None),
    );
    (served, site)
}

fn full() -> Actor {
    Actor::Ours(Scope::Full)
}

fn b(n: u32) -> Bound {
    Bound::new(n).unwrap()
}

fn ok(law: laws::Law) {
    if let Err(e) = law {
        panic!("{}: {}", e.law, e.what);
    }
}

fn both() -> [World; 2] {
    [World::same_item(), World::split()]
}

#[test]
fn removing_an_absent_mark_is_done_through_the_socket() {
    for w in both() {
        let w = w.ticket(1, |t| t.title("a ticket").mark(Mark::Epic));
        let (_served, site) = served(&w, Socket::Dispatch);
        let mut h = site.ticket_writes(&full(), C).unwrap();
        ok(laws::tickets::removing_an_absent_mark_is_done(
            h.as_mut(),
            &w.key(1),
            &Mark::State(State::Running),
        ));
    }
}

#[test]
fn closing_a_closed_ticket_is_done_through_the_socket() {
    for w in both() {
        let w = w.ticket(1, |t| t.title("done").closed(CloseReason::Done));
        let (_served, site) = served(&w, Socket::Cycle);
        let mut h = site.ticket_writes(&full(), C).unwrap();
        ok(laws::tickets::closing_a_closed_ticket_is_done(
            h.as_mut(),
            &w.key(1),
            &CloseReason::NotPlanned,
        ));
    }
}

#[test]
fn a_part_of_another_parent_is_refused_through_the_socket() {
    for w in both() {
        let w = w
            .ticket(3, |t| t.title("a part"))
            .ticket(2, |t| t.title("another whole"));
        let k3 = w.key(3);
        let w = w.ticket(1, |t| t.title("the whole").part(k3.clone()));
        let (_served, site) = served(&w, Socket::Console);
        let mut h = site.ticket_writes(&full(), C).unwrap();
        ok(laws::tickets::a_part_of_another_parent_is_refused(
            h.as_mut(),
            &w.key(1),
            &w.key(2),
            &k3,
        ));
    }
}

#[test]
fn an_account_that_cannot_be_assigned_is_refused_through_the_socket() {
    for w in both() {
        let w = w
            .with_account("mallory", AccountKind::Person, Standing::None)
            .ticket(1, |t| t.title("a ticket"));
        let (_served, site) = served(&w, Socket::Dispatch);
        let mut h = site.ticket_writes(&full(), C).unwrap();
        ok(
            laws::tickets::an_account_that_cannot_be_assigned_is_refused(
                h.as_mut(),
                &w.key(1),
                &AccountId::new("id-mallory"),
            ),
        );
    }
}

#[test]
fn carrying_any_takes_any_of_the_marks_through_the_socket() {
    for w in both() {
        let w = w
            .ticket(1, |t| t.title("running").mark(Mark::State(State::Running)))
            .ticket(2, |t| t.title("plain"))
            .ticket(3, |t| {
                t.title("both")
                    .mark(Mark::State(State::Running))
                    .mark(Mark::Epic)
            })
            .ticket(4, |t| t.title("an epic").mark(Mark::Epic));
        let (_served, site) = served(&w, Socket::Mcp);
        let mut h = site.tickets(&full(), C).unwrap();
        let marks = [Mark::State(State::Running), Mark::Epic];
        ok(laws::tickets::carrying_any_takes_any_of_the_marks(
            h.as_mut(),
            &marks,
            b(50),
        ));
        let any = Filter {
            carrying_any: marks.to_vec(),
            ..Filter::default()
        };
        let keys: Vec<_> = h
            .list(&any, b(50))
            .unwrap()
            .into_items()
            .into_iter()
            .map(|d| d.key)
            .collect();
        assert_eq!(keys, vec![w.key(1), w.key(3), w.key(4)]);
    }
}

/// Files a caller holds, by sum.
struct Files(Vec<(Sum, Vec<u8>)>);

impl Blobs for Files {
    fn open(&self, sum: &Sum) -> Option<Box<dyn Read + '_>> {
        self.0
            .iter()
            .find(|(s, _)| s == sum)
            .map(|(_, b)| Box::new(&b[..]) as Box<dyn Read>)
    }
}

#[test]
fn a_closed_proposal_opens_anew_with_its_files_sent_along() {
    for w in both() {
        let bytes = b"2.0.0\n".to_vec();
        let sum = Sum {
            sha256: Sha256::new("a".repeat(64)).unwrap(),
            len: bytes.len() as u64,
        };
        let blobs = Files(vec![(sum.clone(), bytes)]);
        let files = vec![(RepoPath::new("VERSION").unwrap(), sum)];
        let branch = Branch::new("bump-3").unwrap();
        let proposal = Proposal {
            base: w.head("main").unwrap(),
            branch: branch.clone(),
            files,
            message: "Propose bump-3".into(),
            change: NewChange {
                head: branch,
                base: Branch::new("main").unwrap(),
                title: "Propose bump-3".into(),
                body: Body::Text("A proposal.".into()),
                draft: false,
                closes: vec![],
            },
            takeover: Takeover::Never,
        };
        let (_served, site) = served(&w, Socket::Cycle);
        let mut h = site.code_host_writes(&full(), C).unwrap();
        ok(laws::code_host::a_closed_proposal_opens_anew(
            h.as_mut(),
            &proposal,
            &blobs,
        ));
    }
}

#[test]
fn a_write_through_the_socket_is_the_fakes_own() {
    let w = World::same_item().ticket(1, |t| t.title("a ticket"));
    let (_served, site) = served(&w, Socket::Dispatch);
    let mut wr = site.ticket_writes(&full(), C).unwrap();
    wr.mark(&w.key(1), &Mark::Epic).unwrap();
    drop(wr);
    // The fake of the same world, asked directly, holds the mark.
    let direct = FakeSite::new(&w);
    let mut h = direct.tickets(&full(), C).unwrap();
    let digest = h.several(&[w.key(1)]).remove(0).1.unwrap();
    assert_eq!(digest.marks, vec![Mark::Epic]);
    // And the socket reads back what the fake reads.
    let mut h = site.tickets(&full(), C).unwrap();
    let over = h.several(&[w.key(1)]).remove(0).1.unwrap();
    assert_eq!(over, digest);
}

#[test]
fn the_socket_decides_the_port_set() {
    let w = World::same_item().ticket(1, |t| t.title("a ticket"));
    // The MCP server reads only.
    let (_served, mcp) = served(&w, Socket::Mcp);
    assert!(mcp.tickets(&full(), C).is_ok());
    assert_eq!(
        mcp.ticket_writes(&full(), C).err(),
        Some(Outcome::Forbidden)
    );
    assert_eq!(
        mcp.code_host_writes(&full(), C).err(),
        Some(Outcome::Forbidden)
    );
    // The plugin gate asks identity alone.
    let (_served, gate) = served(&w, Socket::PluginGate);
    assert!(gate.identity(&full(), C).is_ok());
    assert_eq!(gate.tickets(&full(), C).err(), Some(Outcome::Forbidden));
}

#[test]
fn the_site_names_its_marks_and_realms_as_the_fake_does() {
    let w = World::same_item();
    let direct = FakeSite::new(&w);
    let (_served, site) = served(&w, Socket::Console);
    assert_eq!(site.realms(), direct.realms());
    for mark in [Mark::Epic, Mark::State(State::Running)] {
        assert_eq!(site.mark_name(&mark), direct.mark_name(&mark));
    }
}

#[test]
fn an_outcome_of_the_fake_crosses_whole() {
    let w = World::same_item();
    let (_served, site) = served(&w, Socket::Dispatch);
    let mut h = site.tickets(&full(), C).unwrap();
    let missing = TicketKey::Number(std::num::NonZeroU64::new(999).unwrap());
    let direct = FakeSite::new(&w)
        .tickets(&full(), C)
        .unwrap()
        .ticket(&missing, Depth::Cut { notes: 0 }, None)
        .err();
    assert!(direct.is_some());
    assert_eq!(
        h.ticket(&missing, Depth::Cut { notes: 0 }, None).err(),
        direct
    );
}

#[test]
fn a_view_past_its_time_stops_unsent() {
    let w = World::same_item().ticket(1, |t| t.title("a ticket"));
    let (_served, site) = served(&w, Socket::Dispatch);
    let past = site.until(At::new(1));
    assert_eq!(
        past.tickets(&full(), C).err(),
        Some(Outcome::Unavailable {
            why: Passing::Timeout,
            sent: Sent::No,
        })
    );
}

#[test]
fn no_directory_given_is_a_site_that_cannot_be_reached() {
    let site = operator::site_with(&|_| None, Socket::Dispatch, Ok(None));
    assert!(site.realms().is_empty());
    let unreached = Outcome::Unavailable {
        why: Passing::Unreachable,
        sent: Sent::No,
    };
    assert_eq!(site.tickets(&full(), C).err(), Some(unreached.clone()));
    assert_eq!(site.ticket_writes(&full(), C).err(), Some(unreached));
    let down = operator::connect_with(&|_| None, Socket::Dispatch, Ok(None), None);
    assert!(down.err().is_some_and(|d| d.why.contains(SOCK_DIR)));
    // Set but empty or blank has its own reason, which names the variable.
    for blank in ["", " "] {
        let down = operator::connect_with(
            &|name| (name == SOCK_DIR).then(|| blank.to_string()),
            Socket::Dispatch,
            Ok(None),
            None,
        );
        let why = down.err().expect("a blank directory is down").why;
        assert!(
            why.contains(&format!("{SOCK_DIR} is set but empty")),
            "{why}"
        );
    }
    // A directory with no host in it is the same.
    let empty = dir();
    assert!(AdapterSite::connect(&empty, Socket::Dispatch, Ok(None)).is_err());
    let _ = std::fs::remove_dir(&empty);
    let _: &dyn Site = &Unreached { why: String::new() };
}

#[test]
fn a_value_that_is_no_text_is_refused_with_the_named_reason() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    // The bytes a unit's environment can hold that are no text. The
    // caller's var_os read gives them lossily, as here, and the
    // operator's check tells them from a name and refuses: never an
    // unset read, never a path that goes looking for a host.
    let bytes = OsStr::from_bytes(b"/run/\xff");
    let lossy = bytes.to_string_lossy().into_owned();
    let found = |name: &str| (name == SOCK_DIR).then(|| lossy.clone());
    let down = operator::sock_dir(&found)
        .err()
        .expect("bytes that are no text are no directory");
    assert!(
        down.why
            .contains(&format!("{SOCK_DIR} is not readable as text")),
        "{}",
        down.why
    );
    // The connect path carries the same reason, so the caller's stop
    // names the variable too.
    let down = operator::connect_with(&found, Socket::Dispatch, Ok(None), None)
        .err()
        .expect("bytes that are no text connect to no host");
    assert!(
        down.why
            .contains(&format!("{SOCK_DIR} is not readable as text")),
        "{}",
        down.why
    );
}

#[test]
fn each_socket_is_made_0660_before_it_is_reachable_and_no_stage_is_left() {
    use std::os::unix::fs::PermissionsExt;
    let at = dir();
    let bound = tehas_adapter_api::sockets::bind(&at).expect("the host's own directory binds");
    for name in tehas_adapter_api::sockets::NAMES {
        let meta = std::fs::symlink_metadata(at.join(name)).expect("each socket is in place");
        assert_eq!(meta.permissions().mode() & 0o777, 0o660, "{name}");
    }
    assert!(
        std::fs::symlink_metadata(at.join(".b")).is_err(),
        "the stage the sockets were made in is gone"
    );
    drop(bound);
    let _ = std::fs::remove_dir_all(&at);
}

/// The writes a site's meter counts: the pin laws read this over the
/// socket and must find none past a pin that is not the project's.
fn writes_sent(site: &dyn Site) -> u32 {
    site.meter()
        .iter()
        .filter(|r| r.pool == Pool::Writes)
        .map(|r| r.calls)
        .sum()
}

/// A world with an open ticket, an open blueprint and an open change,
/// the writes the pin's laws aim at, beside the code host that names the
/// project (the same fixture `console/ports/tests/laws.rs` builds).
fn pin_world(w: World) -> (World, TicketKey, BlueprintNo, ChangeNo) {
    let b = match w.key(1) {
        TicketKey::Number(_) => 1,
        TicketKey::Key(_) => 101,
    } + 1;
    let n = match w.key(1) {
        TicketKey::Number(_) => 50,
        TicketKey::Key(_) => 501,
    };
    let key = w.key(1);
    let w = w
        .ticket(1, |t| t.title("open"))
        .blueprint(b, |p| p.title("open"))
        .change(n, "work", |c| c.title("open"));
    (
        w,
        key,
        BlueprintNo::new(b).unwrap(),
        ChangeNo::new(n).unwrap(),
    )
}

#[test]
fn the_meter_over_the_socket_is_the_hosts_own() {
    // The caller keeps no meter of its own: reads on a write handle and
    // calls the host never ran move nothing, and what reads back is the
    // host's rows whole (10.5).
    let w = World::same_item().ticket(1, |t| t.title("a ticket"));
    let fake = Arc::new(FakeSite::new(&w));
    let served = Served::start(&dir(), fake.clone()).expect("the sockets bind");
    let site = served.site(Socket::Dispatch);
    let mut wr = site.ticket_writes(&full(), C).expect("a write handle");
    // Reads on a write handle: the caller used to count these as writes
    // of the handle's port. The host counts what it ran, under its own
    // pool.
    wr.ticket(&w.key(1), Depth::Cut { notes: 0 }, None)
        .expect("a read on the write handle");
    assert_eq!(writes_sent(site.as_ref()), 0, "a read crossed no write");
    wr.mark(&w.key(1), &Mark::Epic).expect("a mark");
    assert_eq!(
        writes_sent(site.as_ref()),
        1,
        "the write that crossed is one"
    );
    assert_eq!(
        site.meter(),
        fake.meter(),
        "the host's rows, caller, port, pool and counts, read back whole"
    );
}

#[test]
fn the_pin_laws_hold_over_the_socket() {
    // The pin's laws (main's #4328) over the caller's own path: a site
    // pinned to an id its code host does not give writes nothing, and
    // the meter the law reads is the host's, so the refused writes never
    // moved it (the merge read's low, answered).
    for w in both() {
        let (w, ticket, blueprint, change) = pin_world(w);
        let mark = Mark::Act(Act::Pause);
        let aimed = laws::pin::Aimed {
            ticket: &ticket,
            mark: &mark,
            blueprint,
            change,
        };
        let fake = Arc::new(FakeSite::new(&w).pinned(ProjectId::new("another")));
        let served = Served::start(&dir(), fake.clone()).expect("the sockets bind");
        let site = operator::site_at(served.dir(), Socket::Dispatch, Ok(None));
        ok(laws::pin::another_projects_id_writes_nothing(
            site.as_ref(),
            C,
            &aimed,
        ));
        ok(laws::pin::another_projects_id_gives_no_push_remote(
            site.as_ref(),
            C,
        ));
        assert_eq!(
            site.meter(),
            fake.meter(),
            "the meter the law read is the host's own"
        );
    }
    for w in both() {
        let (w, ticket, blueprint, change) = pin_world(w);
        let mark = Mark::Act(Act::Pause);
        let aimed = laws::pin::Aimed {
            ticket: &ticket,
            mark: &mark,
            blueprint,
            change,
        };
        let fake = Arc::new(FakeSite::new(&w).pinned(w.project_id()));
        let served = Served::start(&dir(), fake.clone()).expect("the sockets bind");
        let site = operator::site_at(served.dir(), Socket::Dispatch, Ok(None));
        ok(laws::pin::its_own_project_is_written(
            site.as_ref(),
            C,
            &aimed,
        ));
        assert_eq!(site.meter(), fake.meter());
        assert!(writes_sent(site.as_ref()) >= 1, "the write crossed");
    }
}

/// The calls the host counted for the code host in one pool: the pin's
/// question is one read of it.
fn code_host_calls(site: &dyn Site, pool: Pool) -> u32 {
    site.meter()
        .iter()
        .filter(|r| r.port == PortName::CodeHost && r.pool == pool)
        .map(|r| r.calls)
        .sum()
}

/// The bytes of the one file the writes that send files give.
const FILE: &[u8] = b"2.0.0\n";

fn file_sum() -> Sum {
    Sum {
        sha256: Sha256::new("a".repeat(64)).unwrap(),
        len: FILE.len() as u64,
    }
}

/// One of each write the ports name, as a `Writer` sends it to its
/// handle (the same set as `console/ports/tests/serde.rs` reads back):
/// with the `close`, `apply` and `prepare_one` a `Writer` does not send,
/// it is every method of the three write handles. The values need not
/// stand in the world: a write past the pin is refused before it is
/// read.
fn every_write(w: &World) -> Vec<Write> {
    let t = w.key(1);
    let item = Item::Ticket(w.key(2));
    let rev = Revision::new("r");
    let edit = MarkerEdit {
        set: vec![Marker::HoldCleared],
        drop: vec![(MarkerKind::Blocked, None)],
    };
    let text = |s: &str| Body::Text(s.into());
    let change = ChangeNo::new(4).unwrap();
    let blueprint = BlueprintNo::new(7).unwrap();
    let commit = CommitId::new("abc1234").unwrap();
    let new_change = NewChange {
        head: Branch::new("work").unwrap(),
        base: Branch::new("main").unwrap(),
        title: "c".into(),
        body: text("body"),
        draft: false,
        closes: vec![],
    };
    let tag = TagName::new("v2.0.0").unwrap();
    vec![
        Write::Mark {
            ticket: t.clone(),
            mark: Mark::Act(Act::Pause),
        },
        Write::Unmark {
            ticket: t.clone(),
            mark: Mark::Epic,
        },
        Write::Close {
            ticket: t.clone(),
            reason: CloseReason::Done,
        },
        Write::Reopen { ticket: t.clone() },
        Write::TicketNote {
            ticket: t.clone(),
            body: text("note"),
            markers: vec![],
        },
        Write::FileTicket(NewTicket {
            title: "new".into(),
            text: text("ticket text"),
            markers: vec![],
            marks: vec![],
            kind: None,
            priority: Priority::Normal,
            target: None,
            parent: None,
        }),
        Write::EditTicket {
            ticket: t.clone(),
            title: Some("t".into()),
            text: Some(text("edited")),
            markers: edit.clone(),
            since: rev.clone(),
        },
        Write::SetKind {
            ticket: t.clone(),
            kind: None,
        },
        Write::SetPriority {
            ticket: t.clone(),
            priority: Priority::Urgent,
        },
        Write::WaitOn {
            ticket: t.clone(),
            on: item.clone(),
        },
        Write::StopWaiting {
            ticket: t.clone(),
            on: item,
        },
        Write::Assign {
            ticket: t.clone(),
            who: AccountId::new("42"),
        },
        Write::AddPart {
            parent: t.clone(),
            child: w.key(3),
        },
        Write::RemovePart {
            parent: t.clone(),
            child: w.key(3),
        },
        Write::NewTarget {
            title: "2.0".into(),
            due: Some(At::new(1)),
        },
        Write::EditTarget {
            id: TargetId::new("t"),
            edit: TargetEdit::Close,
        },
        Write::SetTarget {
            ticket: t,
            target: Some(TargetId::new("t")),
        },
        Write::Prepare,
        Write::EnsureMark(MarkSpec {
            name: MarkName::new("area: docs").unwrap(),
            colour: None,
            about: None,
        }),
        Write::OpenBlueprint(NewBlueprint {
            title: "b".into(),
            body: text("blueprint body"),
            markers: vec![],
        }),
        Write::EditBlueprint {
            no: blueprint,
            title: None,
            body: Some(text("edited body")),
            markers: MarkerEdit::default(),
            since: rev.clone(),
        },
        Write::Comment {
            on: blueprint,
            body: text("comment"),
            markers: vec![],
        },
        Write::EditComment {
            id: CommentId::new("c"),
            body: text("ticked"),
            markers: edit.clone(),
            since: rev,
        },
        Write::CloseBlueprint {
            no: blueprint,
            done: true,
        },
        Write::OpenChange(new_change.clone()),
        Write::EditChange {
            no: change,
            title: None,
            body: Some(text("stamped")),
            markers: edit,
        },
        Write::MarkChange {
            no: change,
            mark: Mark::State(State::Refreshing),
        },
        Write::UnmarkChange {
            no: change,
            mark: Mark::State(State::Refreshing),
        },
        Write::CommentChange {
            no: change,
            body: text("review"),
            markers: vec![],
        },
        Write::CloseChange { no: change },
        Write::Merge {
            no: change,
            head: commit.clone(),
            how: MergeHow::Squash,
        },
        Write::Propose(Proposal {
            base: commit.clone(),
            branch: Branch::new("bump").unwrap(),
            files: vec![(RepoPath::new("VERSION").unwrap(), file_sum())],
            message: "Bump".into(),
            change: new_change,
            takeover: Takeover::Never,
        }),
        Write::Tag {
            name: tag.clone(),
            at: commit.clone(),
        },
        Write::SetStatus {
            at: commit,
            status: Status {
                name: "tehas".into(),
                state: StatusState::Passed,
                about: "ok".into(),
                link: None,
            },
        },
        Write::NewRelease(NewRelease {
            tag,
            title: "2.0.0".into(),
            notes: text("notes"),
            draft: true,
            prerelease: false,
        }),
        Write::Upload {
            release: ReleaseId::new("r"),
            name: FileName::new("tehas.tar.gz").unwrap(),
            file: file_sum(),
        },
        Write::PublishRelease {
            release: ReleaseId::new("r"),
        },
    ]
}

/// Each write of the three write handles of `site`, and a push remote of
/// its code host handle and of its code host write handle: what each
/// answered other than done, by name.
fn write_everything(site: &dyn Site, w: &World) -> Vec<(String, Option<Outcome>)> {
    let files = Files(vec![(file_sum(), FILE.to_vec())]);
    let mut writer = Writer {
        tickets: site
            .ticket_writes(&full(), C)
            .expect("a tickets write handle"),
        blueprints: site
            .blueprint_writes(&full(), C)
            .expect("a blueprints write handle"),
        code_host: site
            .code_host_writes(&full(), C)
            .expect("a code host write handle"),
    };
    let mut answers: Vec<(String, Option<Outcome>)> = every_write(w)
        .iter()
        .map(|write| {
            let name = format!("{:?}", write.kind());
            (name, writer.send(write, &files).err())
        })
        .collect();
    let key = w.key(1);
    answers.push((
        "close".into(),
        writer.tickets.close(&key, &CloseReason::Done).err(),
    ));
    let step = Step {
        mark: vec![Mark::Act(Act::Pause)],
        ..Step::default()
    };
    let (applied, _) = writer.tickets.apply(&key, &step);
    answers.push(("apply".into(), applied.stopped.map(|(_, o)| o)));
    answers.push((
        "prepare-one".into(),
        writer.tickets.prepare_one(&Mark::Epic).err(),
    ));
    answers.push((
        "push remote of the write handle".into(),
        writer.code_host.remote(Access::Push).err(),
    ));
    let mut c = site.code_host(&full(), C).expect("a code host handle");
    answers.push(("push remote".into(), c.remote(Access::Push).err()));
    answers
}

/// What a write past the pin answers, as the shim and the native site
/// answer it.
const REFUSED: Option<Outcome> = Some(Outcome::Unread(Unread::Inconsistent));

#[test]
fn a_caller_pinned_to_another_id_writes_nothing_over_an_unpinned_host() {
    // The adapter host pins nothing of its own: the caller holds the id
    // on record. Every write of every write handle, and every push
    // remote, is refused; what reached the host is the question of the
    // id alone, one per refused write, and no write.
    for w in both() {
        let (w, ticket, blueprint, change) = pin_world(w);
        let fake = Arc::new(FakeSite::new(&w));
        let served = Served::start(&dir(), fake.clone()).expect("the sockets bind");
        let site = operator::site_at(
            served.dir(),
            Socket::Dispatch,
            Ok(Some(ProjectId::new("another"))),
        );
        let asked = code_host_calls(site.as_ref(), Pool::Calls);
        let answers = write_everything(site.as_ref(), &w);
        for (name, answer) in &answers {
            assert_eq!(answer, &REFUSED, "{name} went past the pin");
        }
        assert_eq!(writes_sent(site.as_ref()), 0, "a write reached the host");
        assert!(w.wrote().is_empty(), "a write reached the world");
        assert_eq!(
            code_host_calls(site.as_ref(), Pool::Calls) - asked,
            answers.len() as u32,
            "beyond one question of the id for each refused write"
        );
        let mark = Mark::Act(Act::Pause);
        let aimed = laws::pin::Aimed {
            ticket: &ticket,
            mark: &mark,
            blueprint,
            change,
        };
        ok(laws::pin::another_projects_id_writes_nothing(
            site.as_ref(),
            C,
            &aimed,
        ));
        ok(laws::pin::another_projects_id_gives_no_push_remote(
            site.as_ref(),
            C,
        ));
        assert_eq!(site.meter(), fake.meter(), "the host's own meter");
    }
}

#[test]
fn a_caller_pinned_to_its_own_id_writes_over_an_unpinned_host() {
    for w in both() {
        let (w, ticket, blueprint, change) = pin_world(w);
        let fake = Arc::new(FakeSite::new(&w));
        let served = Served::start(&dir(), fake.clone()).expect("the sockets bind");
        let site = operator::site_at(served.dir(), Socket::Dispatch, Ok(Some(w.project_id())));
        let mark = Mark::Act(Act::Pause);
        let aimed = laws::pin::Aimed {
            ticket: &ticket,
            mark: &mark,
            blueprint,
            change,
        };
        ok(laws::pin::its_own_project_is_written(
            site.as_ref(),
            C,
            &aimed,
        ));
        assert!(writes_sent(site.as_ref()) >= 1, "the write crossed");
        // One question of the id for the tickets write handle's mark, and
        // one for each handle's push remote beside the remote itself.
        assert_eq!(
            code_host_calls(site.as_ref(), Pool::Calls),
            1 + 2 + 2,
            "the id was asked once a handle"
        );
    }
}

#[test]
fn a_caller_whose_record_cannot_be_read_writes_nothing_and_asks_nothing() {
    // Err: the record of the id could not be read. Every write and every
    // push remote is refused before anything is sent: the host's meter
    // and the world stand as they were, and no id is asked.
    for w in both() {
        let (w, _, _, _) = pin_world(w);
        let fake = Arc::new(FakeSite::new(&w));
        let served = Served::start(&dir(), fake.clone()).expect("the sockets bind");
        let site = operator::site_at(
            served.dir(),
            Socket::Dispatch,
            Err("the store did not answer".to_string()),
        );
        let before = fake.meter();
        for (name, answer) in write_everything(site.as_ref(), &w) {
            assert_eq!(answer, REFUSED, "{name} went on an unread record");
        }
        assert_eq!(fake.meter(), before, "something reached the host");
        assert!(w.wrote().is_empty(), "a write reached the world");
    }
}

#[test]
fn a_caller_with_no_id_on_record_asks_none() {
    // Ok(None): nothing pinned. A write and a push remote go, and no id
    // is asked: the code host's one call is the remote itself.
    let (w, ticket, _, _) = pin_world(World::same_item());
    let fake = Arc::new(FakeSite::new(&w));
    let served = Served::start(&dir(), fake.clone()).expect("the sockets bind");
    let site = operator::site_at(served.dir(), Socket::Dispatch, Ok(None));
    let mut t = site.ticket_writes(&full(), C).expect("a write handle");
    t.mark(&ticket, &Mark::Act(Act::Pause)).expect("a mark");
    assert_eq!(
        code_host_calls(site.as_ref(), Pool::Calls),
        0,
        "an id asked"
    );
    let mut c = site.code_host(&full(), C).expect("a code host handle");
    c.remote(Access::Push).expect("a push remote");
    assert_eq!(
        code_host_calls(site.as_ref(), Pool::Calls),
        1,
        "an id asked"
    );
}

#[test]
fn a_pinned_caller_asks_the_id_once_a_link_and_again_after_a_reconnect() {
    // The host makes a new instance for each connection, so what the
    // caller confirmed is tied to the connection it asked on: once per
    // handle there, and again on the next one. The gap is the one past
    // which the site gives an idle connection up.
    let (w, ticket, _, _) = pin_world(World::same_item());
    let fake = Arc::new(FakeSite::new(&w));
    let served = Served::start(&dir(), fake.clone()).expect("the sockets bind");
    let site = operator::site_at(served.dir(), Socket::Dispatch, Ok(Some(w.project_id())));
    let mark = Mark::Act(Act::Pause);
    let asked = || code_host_calls(site.as_ref(), Pool::Calls);
    let mut t = site.ticket_writes(&full(), C).expect("a write handle");
    let mut c = site.code_host(&full(), C).expect("a code host handle");
    t.mark(&ticket, &mark).expect("a mark");
    t.unmark(&ticket, &mark).expect("an unmark");
    assert_eq!(asked(), 1, "one question for the write handle");
    c.remote(Access::Push).expect("a push remote");
    c.remote(Access::Push).expect("a push remote again");
    // Each remote is a call of the code host itself, beside the question.
    assert_eq!(asked(), 1 + 1 + 2, "one question for the code host handle");
    std::thread::sleep(tehas_adapter_api::caller::QUIET * 3 + Duration::from_secs(1));
    t.mark(&ticket, &mark).expect("a mark after the gap");
    assert_eq!(asked(), 4 + 1, "the write handle asked again");
    c.remote(Access::Push).expect("a push remote after the gap");
    assert_eq!(asked(), 5 + 1 + 1, "the code host handle asked again");
}

#[test]
fn a_silent_caller_is_closed_by_the_read_timeout() {
    // A caller that connects and says nothing holds no host thread for
    // ever: the served side reads with a quiet limit of its own and
    // closes the silence (10.5). The host waits four of the caller's
    // quiet limits for a call frame, so the wait plus room ends closed.
    let w = World::same_item();
    let served = Served::start(&dir(), Arc::new(FakeSite::new(&w))).expect("the sockets bind");
    let mut stream = UnixStream::connect(served.dir().join(Socket::Dispatch.name()))
        .expect("the laws may connect");
    std::thread::sleep(tehas_adapter_api::caller::QUIET * 4 + Duration::from_secs(3));
    let mut byte = [0u8; 1];
    match stream.read(&mut byte) {
        Ok(0) => {}
        other => panic!("a silent caller held its connection open: {other:?}"),
    }
}

#[test]
fn an_over_cap_connection_is_refused() {
    // One socket serves at most sixteen live connections: past them a
    // connection is closed on sight, so no caller makes threads on the
    // host without end (10.5). The site's own connection holds one
    // place, then twenty-four raw ones ask for the rest.
    let w = World::same_item().ticket(1, |t| t.title("a ticket"));
    let served = Served::start(&dir(), Arc::new(FakeSite::new(&w))).expect("the sockets bind");
    let site = served.site(Socket::Dispatch);
    assert!(
        site.tickets(&full(), C).is_ok(),
        "an under-cap caller is answered"
    );
    let path = served.dir().join(Socket::Dispatch.name());
    let mut streams = Vec::new();
    for _ in 0..24 {
        streams.push(UnixStream::connect(&path).expect("the laws may connect"));
    }
    // A connection past the bound is closed on sight: the read that
    // answers so arrives at once, not one quiet limit later when the
    // host would close a silent connection of its own accord. The
    // whole read here stays far inside that limit, so only the close
    // on sight can answer it: half a second for each of the twenty
    // four is still less than the twenty the host waits on silence.
    let mut refused = 0;
    for stream in streams.iter_mut() {
        stream
            .set_read_timeout(Some(Duration::from_millis(500)))
            .expect("a wait for a close that must come at once");
        let mut byte = [0u8; 1];
        if matches!(stream.read(&mut byte), Ok(0)) {
            refused += 1;
        }
    }
    assert!(
        refused >= 8,
        "sixteen is the bound: eight of the twenty-four must be refused on sight, {refused} were"
    );
}

#[test]
fn an_over_bound_handle_map_refuses() {
    // One connection opens at most thirty-two handles: past the bound an
    // open is refused with nothing spent, and the handles made before it
    // still answer their port (10.5).
    let w = World::same_item().ticket(1, |t| t.title("a ticket"));
    let served = Served::start(&dir(), Arc::new(FakeSite::new(&w))).expect("the sockets bind");
    let site = served.site(Socket::Dispatch);
    let mut handles = Vec::new();
    let mut refusal = None;
    for _ in 0..48 {
        match site.tickets(&full(), C) {
            Ok(h) => handles.push(h),
            Err(why) => {
                refusal = Some(why);
                break;
            }
        }
    }
    let why = refusal.expect("the host bounds the handles of one connection");
    assert_eq!(
        why,
        Outcome::Unavailable {
            why: Passing::Server,
            sent: Sent::No,
        },
        "past the bound an open is refused with nothing spent"
    );
    assert!(
        handles.len() >= 24,
        "the bound is generous: {} handles were made before it",
        handles.len()
    );
    assert!(
        handles
            .first_mut()
            .expect("handles before the bound")
            .count(&Filter::default())
            .is_ok(),
        "a handle made before the bound still answers its port"
    );
}

#[test]
fn a_handle_answers_at_once_after_an_idle_gap() {
    // The site gives a connection idle past its own limit up, but a
    // handle that survives the gap is opened again on the fresh one:
    // its first call after the gap answers, refused for no number the
    // old connection knew (tehas-factory #3325). The window is the
    // site's own: three of the quiet limits is where the site gives the
    // connection up, four is where the host closes silence, so the site
    // is first.
    let w = World::same_item().ticket(1, |t| t.title("a ticket"));
    let (_served, site) = served(&w, Socket::Dispatch);
    let mut h = site.tickets(&full(), C).expect("a handle");
    h.count(&Filter::default())
        .expect("a call on the live connection");
    std::thread::sleep(tehas_adapter_api::caller::QUIET * 3 + Duration::from_secs(1));
    h.count(&Filter::default())
        .expect("the first call after the gap is answered, not refused");
}

#[test]
fn a_directory_others_may_write_to_or_a_link_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    for mode in [0o770, 0o757, 0o777] {
        let at = dir();
        std::fs::set_permissions(&at, std::fs::Permissions::from_mode(mode)).unwrap();
        let got = tehas_adapter_api::sockets::bind(&at);
        assert!(got.is_err(), "{mode:o} must be refused");
        assert!(
            std::fs::read_dir(&at).unwrap().next().is_none(),
            "{mode:o}: nothing is made in it"
        );
        let _ = std::fs::remove_dir_all(&at);
    }
    let real = dir();
    let link = real.with_extension("l");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    assert!(
        tehas_adapter_api::sockets::bind(&link).is_err(),
        "a link is not followed"
    );
    assert!(std::fs::read_dir(&real).unwrap().next().is_none());
    let _ = std::fs::remove_file(&link);
    let _ = std::fs::remove_dir_all(&real);
}
