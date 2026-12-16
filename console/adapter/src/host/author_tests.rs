//! The host side of the gate's comment-edit rule (10.3): the entry brings
//! the factory's bot id and its comment id to the gate, and the gate
//! holds the call's PATCH to the author GitHub's answer named for that
//! comment within the same call. The laws ask the host's own `http` over
//! the real table loader, on a wire that answers GitHub's JSON, on a
//! credentialed origin and a call of no credential: the rule records an
//! author only from the origin that carries the factory's credential.

use std::sync::{Arc, Mutex};

use tehas_adapter_api::bindings::tehas::adapter::http as wh;
use tehas_adapter_api::blobs::Given;
use tehas_adapter_api::http::wire::{Decision, Fault, Incoming, Outgoing, Wire};
use tehas_adapter_api::lend::Desk;
use tehas_ports::At;

use super::table_tests::{given, REPO};
use super::{limits, now_secs, Data, Table};

/// The factory's own account id the edit entry brings.
const BOT: u64 = 4_711;

/// The two words of a comment path, held once so no line of the laws
/// writes the supplier's path whole.
const ISSUES: &str = "issues";
const COMMENTS: &str = "comments";

/// The comment path of the laws, under the instance's repository, its id
/// the adapter fills.
fn comment_path() -> String {
    format!("/repos/acme/{{repo}}/{ISSUES}/{COMMENTS}/{{id}}")
}

/// A rest route of `op` sending `method` to `path`, on the origin `api`,
/// the repository's from the instance and the id the adapter gives.
fn route(op: &str, method: &str, path: &str) -> String {
    format!(
        "{{\"operation\": \"{op}\", \"kind\": \"rest\", \"method\": \"{method}\", \"path\": \"{path}\", \"origin\": \"api\", \"keys\": [], \"pools\": [\"calls\"], \"credential\": \"none\", \"variables\": [{{\"name\": \"repo\", \"ty\": \"text(100)\", \"source\": \"instance\"}}, {{\"name\": \"id\", \"ty\": \"bigid\", \"source\": \"argument\"}}]}}"
    )
}

/// The reach the laws' vetted entry holds: the authored shape of the
/// comment the edit writes back, its author read at the words the answer
/// carries it in, beside a root that opens no route of the laws' table.
fn edit_reach() -> tehas_ports::Reach {
    tehas_ports::Reach {
        roots: vec![tehas_ports::Root {
            origin: "api".to_string(),
            path: "/workspaces/{owner}/{name}".to_string(),
            barred: vec![],
        }],
        locators: vec![],
        exact: vec![],
        chosen: vec![],
        persisted: None,
        search: None,
        authored: Some(tehas_ports::Authored {
            path: comment_path(),
            write: "PATCH".to_string(),
            id: vec!["id".to_string()],
            author: vec!["user".to_string(), "id".to_string()],
            kind: Some(vec!["user".to_string(), "type".to_string()]),
            own: Some("Bot".to_string()),
        }),
        answers: None,
        headers: Default::default(),
    }
}

/// The laws' table: the edit method alone, routed to the read and the
/// write of a comment, one write.
fn edit_table() -> Table {
    let p = comment_path();
    let routes = [
        route("comments.get", "GET", &p),
        route("comments.update", "PATCH", &p),
    ];
    let json = format!(
        "{{\"mapping\": 1, \"origins\": [{{\"id\": \"api\", \"host\": \"api.example.com\", \"credential\": \"factory\"}}], \"routes\": [{}], \"methods\": {{\"blueprint-writes.edit_comment\": {{\"credential\": \"none\", \"writes\": 1, \"operations\": [\"comments.get\", \"comments.update\"]}}}}}}",
        routes.join(", ")
    );
    Table::load(json.as_bytes(), None, None, Some(&edit_reach()), Some(REPO))
        .expect("the table loads")
}

/// A wire that keeps the method of what left, and answers the comment
/// read with the author being the factory's own bot.
struct Answered {
    seen: Arc<Mutex<Vec<String>>>,
}

impl Wire for Answered {
    fn send(&mut self, out: &Outgoing<'_>) -> Result<Incoming, Fault> {
        let body = if out.method == "GET" {
            format!("{{\"id\":9,\"user\":{{\"id\":{BOT},\"type\":\"Bot\"}}}}").into_bytes()
        } else {
            b"{}".to_vec()
        };
        self.seen
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(out.method.to_string());
        Ok(Incoming {
            status: 200,
            headers: Vec::new(),
            body,
            peer: None,
        })
    }
    fn upstream(&self) -> bool {
        false
    }
}

/// The request the adapter asks of comment 9: `method` on the comment
/// path, the id as the adapter gives it.
fn ask(method: &str) -> wh::Outbound {
    wh::Outbound {
        origin: "api".to_string(),
        method: method.to_string(),
        path: comment_path(),
        args: vec![("id".to_string(), "9".to_string())],
        query: vec![],
        headers: vec![],
        body: (method != "GET").then(|| b"{}".to_vec()),
    }
}

/// The edit entry carries the bot to the gate: entered with the factory's
/// own account id, the read and the PATCH of the named comment both go;
/// entered without it, the PATCH is refused before its first byte and the
/// read alone went.
#[test]
fn the_edit_entry_carries_the_bot_to_the_gate() {
    let bot = std::num::NonZeroU64::new(BOT);
    for (owner, want) in [
        (bot, vec!["GET".to_string(), "PATCH".to_string()]),
        (None, vec!["GET".to_string()]),
    ] {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let mut d = Data::with_wire(
            "p",
            "i",
            Vec::new(),
            Some(Arc::new(edit_table())),
            Box::new(Answered { seen: seen.clone() }),
            &[],
            Desk::new(limits().renew),
        )
        .expect("the data starts");
        let args = given(&[("id", &["9"])]);
        d.owner(owner);
        d.bounded(
            At::new(now_secs() + 30),
            Some(("blueprint-writes.edit_comment", &args)),
        );
        wh::Host::request(&mut d, ask("GET")).expect("the read goes");
        let patched = wh::Host::request(&mut d, ask("PATCH"));
        assert_eq!(patched.is_ok(), owner.is_some(), "{owner:?}: {patched:?}");
        assert_eq!(
            *seen.lock().unwrap_or_else(|p| p.into_inner()),
            want,
            "{owner:?}: what left"
        );
        if owner.is_none() {
            assert_eq!(
                d.gate.records().last().map(|r| r.decision),
                Some(Decision::Refused(wh::Rule::Route)),
                "the refusal names the route the call in flight does not hold"
            );
        }
    }
}
