//! The agent's whole road: a caller's site over the agent's socket, the
//! component the pin names, and the upstream's wire. The law needs the
//! staged release. Without it the law is ignored and never green, and
//! where it is asked for by name it fails; `scripts/pinworld-laws.sh`
//! asks for it.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use tehas_adapter_api::lend::Desk;
use tehas_adapter_api::serve;
use tehas_adapter_api::site::{AdapterSite, Lender};
use tehas_adapter_api::sockets::{self, Serve};
use tehas_ports::{Actor, Caller, ChangeNo, CommitId, MergeHow, Outcome, Scope, Site, Token};

use super::person_laws::laws::{COMMENT, PULL};
use super::pinworld_laws::{staged, REPO};
use super::sent_tests::common::temp;
use super::{instance, limits, live_calls_lock, Held, Runtime, COMPONENT_PIN, DEFAULT_ENTRIES};
use crate::egress::config::tests::{answer_bytes, fake, today, upstream_on, Act, A, HERE, NAME};
use crate::egress::Way;

/// The agent's lender: its scope word and the upstream's address, and no
/// token.
struct Word;

impl Lender for Word {
    fn lend(&self) -> Option<Token> {
        None
    }
    fn scope(&self) -> Option<Scope> {
        Some(Scope::Agent)
    }
    fn resolved(&self, _within: Option<Duration>) -> Vec<(String, Vec<IpAddr>)> {
        vec![(NAME.to_string(), vec![IpAddr::V4(HERE)])]
    }
}

/// A comment on a change, written through the pinned component, leaves for
/// the upstream under the scope word `agent` and no token. A merge on the
/// same handle is refused and nothing leaves.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn an_agents_write_leaves_the_pinned_component_under_its_own_word() {
    let dir = staged().expect("TEHAS_PINWORLD_DIR names the staged release");
    let json = [("content-type", "application/json")];
    // The component holds the change to its labels, and the comment's link
    // to the change it was written on.
    let pull = PULL.replacen('{', r#"{"labels":[],"#, 1);
    let comment = COMMENT.replace("issues/7", "pull/9");
    let gateway = fake(
        A,
        vec![
            Act::Answer(answer_bytes(200, &json, pull.as_bytes())),
            Act::Answer(answer_bytes(201, &json, comment.as_bytes())),
        ],
    );
    let up = upstream_on(gateway.port, &["upstream-a"], "client-long", today);
    let rt = Runtime::open_held(
        &dir.join("adapter.wasm"),
        "i",
        &[],
        Some(REPO),
        Held::Pinned {
            pin: COMPONENT_PIN.to_string(),
            defaults: DEFAULT_ENTRIES.to_vec(),
        },
    )
    .expect("the pinned component opens");
    assert!(rt.held().is_none(), "it is held: {:?}", rt.held());

    let folder = temp();
    let socket = folder.0.join("agent");
    // No law sets the record's word while this law's connection reads it.
    let _share = live_calls_lock::reading();
    let listener = sockets::bind_agent(&socket).expect("the agent's socket binds");
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let desk = Desk::new(limits().renew);
            let site = instance(&rt, &desk, Some(Way::Upstream(up.clone()))).expect("an instance");
            serve::answer_agent(stream, &site, &desk);
        }
    });

    let site = AdapterSite::connect_lending(&socket, Serve::Agent, Ok(None), Arc::new(Word))
        .expect("the agent connects");
    let mut writes = site
        .code_host_writes(&Actor::Ours(Scope::Agent), Caller::new("law.agent"))
        .expect("the handle opens");
    let no = ChangeNo::new(9).expect("a number");
    let made = writes.comment_change(no, "a note", &[]);
    let saw = String::from_utf8_lossy(&gateway.plain()).to_lowercase();
    assert!(made.is_ok(), "the comment ended {made:?}, after {saw}");
    assert!(
        saw.contains("post ") && saw.contains("a note"),
        "the comment left: {saw}"
    );
    assert!(
        saw.contains("tehas-port-method: code-host-writes.comment_change"),
        "{saw}"
    );
    assert_eq!(
        saw.matches("tehas-scope: agent\r\n").count(),
        saw.matches("tehas-scope: ").count(),
        "each request names the agent's word: {saw}"
    );
    assert!(saw.contains("tehas-scope: agent\r\n"), "{saw}");
    assert!(!saw.contains("authorization"), "no token leaves: {saw}");

    let left = gateway.accepts();
    let head = CommitId::new("0123456789abcdef0123456789abcdef01234567").expect("a commit");
    let merged = writes.merge(no, &head, MergeHow::Squash);
    assert_eq!(merged, Err(Outcome::Forbidden));
    assert_eq!(gateway.accepts(), left, "nothing left for the merge");
}
