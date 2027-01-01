//! How a gate reads one ask of the operator (docs/specs/
//! 2026-11-25-plugins-2.0.0-operator.md, part 1.2; decision 32, and the
//! rule of #4219 that ties a reply to its ask): no answer is never an
//! allow, and the gate's policy holds when the operator is down. The
//! chain asks the operator once and reads the ending through `gate_of`,
//! the one way that reading exists: an ending other than a returned
//! answer holds the act, whatever the grant's policy, and bytes that are
//! no answer of this api hold too. Nothing else may read an ask of the
//! operator as permission.

use tehas_core::plugin::door::Ended;
use tehas_core::plugin::gate::{Gated, NoAnswer};
use tehas_operator::ask::gate_of;
use tehas_operator::service::{Stopped, DOOR_REFUSALS, REFUSALS};
use tehas_operator::Cause;

fn read(answer: Result<&[u8], &Stopped>) -> Gated {
    gate_of(answer)
}

/// The one way that allows: an answer that came back and says so.
#[test]
fn an_allow_that_came_back_allows() {
    let gate = read(Ok(br#"{"api":1,"answer":"allow"}"#));
    assert_eq!(gate, Gated::Allow);
    assert!(!gate.holds());
    assert_eq!(gate.text("guard"), None);
}

#[test]
fn a_refusal_that_came_back_holds_and_is_refused() {
    let gate = read(Ok(br#"{"api":1,"answer":"refuse","why":"not today"}"#));
    assert!(gate.holds());
    assert!(gate.refused());
    assert_eq!(
        gate.text("guard").as_deref(),
        Some("plugin guard refused: not today")
    );
}

/// A run that returned bytes answers nothing unless they read: the
/// answer cut short, an empty answer and a bare word all hold.
#[test]
fn bytes_that_are_no_answer_hold() {
    let cut = br#"{"api":1,"answer":"allow""#;
    for bytes in [b"".as_slice(), b"allow", &cut[..]] {
        let gate = read(Ok(bytes));
        assert_eq!(gate, Gated::Unavailable(NoAnswer::Garbage), "{bytes:?}");
        assert!(gate.holds(), "{bytes:?} must hold the act");
        assert!(!gate.refused(), "bytes that do not read are no refusal");
    }
}

/// Every way an ask of the operator can end with no answer holds, is
/// not a refusal, and its held text names the plugin unavailable and
/// says why (part 1.2). No socket, a peer the door refused, a run the
/// door refused, a run that passed a limit, a run that failed, an
/// operator that is down, one that died mid-answer and one that stayed
/// quiet all read the same way: no permission.
#[test]
fn every_end_of_the_operator_holds_the_gate() {
    let ends: [(Stopped, NoAnswer); 11] = [
        (Stopped::Peer(REFUSALS[1]), NoAnswer::Down),
        (Stopped::Peer(REFUSALS[2]), NoAnswer::Down),
        (Stopped::Refused(DOOR_REFUSALS[0]), NoAnswer::Down),
        (Stopped::Ended(Ended::Full), NoAnswer::Busy),
        (
            Stopped::Ended(Ended::Trapped(Cause::Memory)),
            NoAnswer::Trapped,
        ),
        (
            Stopped::Ended(Ended::Trapped(Cause::Time)),
            NoAnswer::Trapped,
        ),
        (
            Stopped::Ended(Ended::Trapped(Cause::Fuel)),
            NoAnswer::Trapped,
        ),
        (
            Stopped::Ended(Ended::Failed("the run failed".into())),
            NoAnswer::Failed,
        ),
        (Stopped::Down, NoAnswer::Down),
        (Stopped::Crashed, NoAnswer::Crashed),
        (Stopped::Late, NoAnswer::Late),
    ];
    for (stopped, no) in ends {
        let gate = read(Err(&stopped));
        assert_eq!(gate, Gated::Unavailable(no), "{stopped:?}");
        assert!(gate.holds(), "{stopped:?} must hold the act");
        assert!(!gate.refused(), "no answer is no refusal: {stopped:?}");
        assert_eq!(
            gate.text("guard").as_deref(),
            Some(format!("plugin guard unavailable: {}", no.reason()).as_str()),
            "the held text says why: {stopped:?}",
        );
    }
}
