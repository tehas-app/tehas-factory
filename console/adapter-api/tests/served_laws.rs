//! The ports' laws through the socket (10.2, 10.6): a `Served` directory
//! answers from the ports' `FakeSite`, and the caller's `AdapterSite`
//! reaches it by the one path every program takes, `operator`. What the
//! fake answers directly, the socket answers whole: every typed argument
//! and answer crosses and comes back as the ports' own value.

use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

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
    let site = operator::site_with(&|name| (name == SOCK_DIR).then(|| given.clone()), socket);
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
    let site = operator::site_with(&|_| None, Socket::Dispatch);
    assert!(site.realms().is_empty());
    let unreached = Outcome::Unavailable {
        why: Passing::Unreachable,
        sent: Sent::No,
    };
    assert_eq!(site.tickets(&full(), C).err(), Some(unreached.clone()));
    assert_eq!(site.ticket_writes(&full(), C).err(), Some(unreached));
    let down = operator::connect_with(&|_| None, Socket::Dispatch);
    assert!(down.err().is_some_and(|d| d.why.contains(SOCK_DIR)));
    // A directory with no host in it is the same.
    let empty = dir();
    assert!(AdapterSite::connect(&empty, Socket::Dispatch).is_err());
    let _ = std::fs::remove_dir(&empty);
    let _: &dyn Site = &Unreached { why: String::new() };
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
