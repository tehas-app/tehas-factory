//! The desk's own laws of the credential port's socket rule
//! (tehas-app/tehas-factory#5179): the gate's socket holds the port for
//! the person's sign-in alone and refuses the other four, and the
//! cycle's socket holds no refusal for any of the five. The runtime is
//! the loaded laws' one, held with nothing installed beside the
//! component, so the only ends a call can reach are the guard's refusal
//! and the held adapter's unsent end: an end other than Forbidden is
//! the desk's own witness that the guard let the call through.

use std::fs;
use std::sync::Arc;

use tehas_adapter_api::credential::{Args, CredentialHost, Method};
use tehas_adapter_api::frame::Item;
use tehas_adapter_api::lend::Desk;
use tehas_adapter_api::sockets::Socket;
use tehas_ports::{Outcome, Passing, Sent};

use super::sent_tests::common::{component, temp, Kind};
use super::table_tests::{corpus_reach, REPO};
use super::{limits, CredentialDesk, Runtime};

/// The five calls, in the order the laws walk them.
const FIVE: [Method; 5] = [
    Method::App,
    Method::IsGroup,
    Method::Mint,
    Method::SignedIn,
    Method::AppMade,
];

/// The calls the gate's socket refuses: all but the sign-in.
const REFUSED: [Method; 4] = [Method::App, Method::IsGroup, Method::Mint, Method::AppMade];

/// The desk of a law, over the held adapter: the component of the
/// asking laws with no routes file beside it, the way out none and no
/// settings row, so the guard is all the desk brings to these ends.
fn held_desk() -> CredentialDesk {
    let dir = temp();
    let wasm = dir.0.join("adapter.wasm");
    fs::write(&wasm, component(Kind::Ask)).expect("the component is written");
    let rt =
        Runtime::open_for(&wasm, "i", &[], Some(REPO), &corpus_reach()).expect("the engine starts");
    CredentialDesk::new(Arc::new(rt), None, false)
}

/// One call of the desk, asked with the arguments of no method's own:
/// the guard runs before any argument is read, so the refused calls
/// need none and the answered ones end on what follows the guard.
fn ask(d: &CredentialDesk, socket: Socket, method: Method) -> Result<Item, Outcome> {
    let args = Args {
        scope: None,
        name: None,
        code: None,
        back: None,
    };
    let desk = Desk::new(limits().renew);
    d.credential(socket, method, &args, None, None, &desk)
}

#[test]
fn the_gate_socket_refuses_the_four_credential_calls() {
    let d = held_desk();
    for method in REFUSED {
        assert_eq!(
            ask(&d, Socket::PluginGate, method),
            Err(Outcome::Forbidden),
            "the gate's socket holds the credential port for the sign-in alone, and {} is not it",
            method.word()
        );
    }
}

#[test]
fn the_gate_socket_lets_the_sign_in_through() {
    let d = held_desk();
    // With no way out the body can only end the held adapter's unsent
    // end: that end, and not the guard's Forbidden, proves the sign-in
    // was let through the rule's gate.
    assert_eq!(
        ask(&d, Socket::PluginGate, Method::SignedIn),
        Err(Outcome::Unavailable {
            why: Passing::Unreachable,
            sent: Sent::No,
        }),
        "the sign-in is the host's own answer on the gate's socket"
    );
}

#[test]
fn the_cycle_socket_holds_no_forbidden_for_any_of_the_five() {
    let d = held_desk();
    for method in FIVE {
        let ended = ask(&d, Socket::Cycle, method);
        assert!(
            !matches!(ended, Err(Outcome::Forbidden)),
            "the cycle's socket serves the credential port whole: {} ended {ended:?}",
            method.word()
        );
    }
}
