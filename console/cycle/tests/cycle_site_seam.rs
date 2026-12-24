//! A cycle's report through the cycle supervisor's own caller socket, as
//! tehas-cycle takes its ports from the operator: the ports' fake served,
//! the report reaching it by the one path a host gives it. The writes it
//! makes, and the ones it makes again when they are refused, are the same
//! as on the fake asked directly (cycle_stop.rs).

mod common;

use common::{count_lines, has, lacks, through, World};
use std::sync::Arc;
use tehas_adapter_api::serve::{Served, ServedSite};
use tehas_adapter_api::sockets::Socket;
use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp};
use tehas_ports::{Refusal, Site};

const PR9: &str = "https://fake.test/acme/widget/c/9";

fn handed_off(w: &mut World) {
    w.ended("handoff", "commit-pr", "feature/x", "");
    w.fx("pr.txt", &format!("{PR9}\n"));
}

/// `site` served on the cycle supervisor's socket.
fn on_the_socket(site: impl Site + 'static) -> ServedSite {
    Served::temp(Arc::new(site))
        .expect("the sockets bind")
        .into_site(Socket::Cycle)
}

/// The fake, refusing every mark taken off the issue `times` times.
fn refuse_unmark(f: FakeSite, times: Option<u32>) -> Faulty<FakeSite> {
    let faulty = Faulty::new(f).on(
        Op::Tickets(TicketsOp::Unmark),
        Fault::Refused(Refusal::Invalid),
    );
    match times {
        Some(n) => faulty.times(n),
        None => faulty,
    }
}

#[test]
fn a_handoff_reports_the_same_writes_through_the_socket() {
    let (_, direct, _) = through("seam-handoff-direct", handed_off, |f| f);
    let (_, served, sent) = through("seam-handoff-served", handed_off, on_the_socket);
    assert_eq!(served, direct);
    has(&served, "mark State(AwaitingMerge)\nunmark State(Running)");
    has(&served, "Pull request waiting for a human");
    assert_eq!(count_lines(&sent, "unmark State(Running)"), 1);
}

#[test]
fn a_label_change_refused_once_is_made_again_through_the_socket() {
    let (_, applied, sent) = through("seam-label-once", handed_off, |f| {
        on_the_socket(refuse_unmark(f, Some(1)))
    });
    assert_eq!(count_lines(&sent, "unmark State(Running)"), 2);
    has(&applied, "mark State(AwaitingMerge)\nunmark State(Running)");
    lacks(&applied, "could not be changed");
}

#[test]
fn after_three_refusals_it_gives_up_and_still_reports_through_the_socket() {
    let (w, applied, sent) = through("seam-label-three", handed_off, |f| {
        on_the_socket(refuse_unmark(f, None))
    });
    assert_eq!(count_lines(&sent, "unmark State(Running)"), 3);
    has(
        &w.report_log(),
        "WARN: label change on #7 failed: off State(Running), on State(AwaitingMerge)",
    );
    // The mark that says what waits is on: the poll takes the other off.
    has(&applied, "mark State(AwaitingMerge)");
    has(&applied, "Pull request waiting for a human");
}
