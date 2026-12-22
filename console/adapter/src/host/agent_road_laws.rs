//! The agent's whole road: a caller's site over the agent's socket, the
//! component the pin names, and the upstream's wire. The laws need the
//! staged release. Without it they are ignored and never green, and
//! where one is asked for by name it fails; `scripts/pinworld-laws.sh`
//! asks for each.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use tehas_adapter_api::lend::Desk;
use tehas_adapter_api::serve;
use tehas_adapter_api::site::{AdapterSite, Lender};
use tehas_adapter_api::sockets::{self, Serve};
use tehas_ports::{
    Actor, Body, Branch, Caller, ChangeNo, CommitId, MarkerEdit, MergeHow, NewChange, Outcome,
    Scope, Site, Token,
};

use super::person_laws::laws::{COMMENT, PULL};
use super::pinworld_laws::{staged, REPO};
use super::sent_tests::common::{temp, Temp};
use super::{instance, limits, live_calls_lock, Held, Runtime, COMPONENT_PIN, DEFAULT_ENTRIES};
use crate::egress::config::tests::{
    answer_bytes, fake, today, upstream_on, Act, Fake, A, HERE, NAME,
};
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

/// The agent's road over the staged release: the pinned component on the
/// agent's socket, its upstream the fake gateway answering `acts` in
/// order, one connection each.
struct Road {
    /// The site the agent dials.
    site: AdapterSite,
    /// The upstream's wire.
    gateway: Fake,
    /// The socket's folder, which lives as long as the law.
    _folder: Temp,
    /// No law sets the record's word while this law's connection reads it.
    _share: live_calls_lock::Reading,
}

fn road(acts: Vec<Act>) -> Road {
    let dir = staged().expect("TEHAS_PINWORLD_DIR names the staged release");
    let gateway = fake(A, acts);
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
    let share = live_calls_lock::reading();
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
    Road {
        site,
        gateway,
        _folder: folder,
        _share: share,
    }
}

/// GitHub's answer of `status` with `body`, in JSON.
fn json(status: u16, body: &str) -> Act {
    let json = [("content-type", "application/json")];
    Act::Answer(answer_bytes(status, &json, body.as_bytes()))
}

/// The change 9 open, held to its labels as the component holds it.
fn pull() -> String {
    PULL.replacen('{', r#"{"labels":[],"#, 1)
}

/// A comment on a change, written through the pinned component, leaves for
/// the upstream under the scope word `agent` and no token. A merge on the
/// same handle is refused and nothing leaves.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn an_agents_write_leaves_the_pinned_component_under_its_own_word() {
    // The component holds the change to its labels, and the comment's link
    // to the change it was written on.
    let comment = COMMENT.replace("issues/7", "pull/9");
    let Road { site, gateway, .. } = &road(vec![json(200, &pull()), json(201, &comment)]);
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

// The writes of a change on a token of issues write alone
// (tehas-app/tehas-factory#5661). GitHub's answers below are made by hand
// in the form its REST reference gives, as the plugin's own laws of
// tehas-app/tehas-plugin-github#350 make them: a token without pull
// requests write takes GitHub's 403 on the pull request's route.

/// GitHub's 403 to the write of a pull request by a token that holds
/// issues write and not pull requests write.
fn no_pull_write() -> Act {
    let headers = [
        ("content-type", "application/json"),
        ("x-ratelimit-limit", "5000"),
        ("x-ratelimit-remaining", "4999"),
        ("x-ratelimit-reset", "1797500000"),
        ("x-ratelimit-resource", "core"),
    ];
    let body = r#"{"message":"Resource not accessible by integration","documentation_url":"https://docs.github.com/rest/pulls/pulls#update-a-pull-request"}"#;
    Act::Answer(answer_bytes(403, &headers, body.as_bytes()))
}

/// The issue of change 9 as the issues route answers it, with `title`
/// and `state`.
fn issue_of_pull(title: &str, state: &str) -> String {
    format!(
        r#"{{"number":9,"id":909,"node_id":"I_9","title":"{title}","body":"b","state":"{state}","html_url":"https://github.com/tehas-app/tehas-factory/pull/9","pull_request":{{"url":"https://api.github.com/repos/tehas-app/tehas-factory/pulls/9","html_url":"https://github.com/tehas-app/tehas-factory/pull/9","merged_at":null}},"user":{{"login":"tehas-person","id":77,"type":"User"}},"labels":[]}}"#
    )
}

/// The requests the gateway saw, lower case, of `verb` on a path that
/// ends in `tail`. A body ends with no line end, so the next request's
/// line may follow it on the same line: each request line is found by
/// its path and the word before it.
fn sent(saw: &str, verb: &str, tail: &str) -> usize {
    let end = format!("{tail} http/1.1");
    saw.match_indices(&end)
        .filter(|(at, _)| {
            let before = &saw[..*at];
            before
                .rfind(' ')
                .is_some_and(|space| before[..=space].ends_with(verb))
        })
        .count()
}

const PULL_PATCH: (&str, &str) = ("patch ", "/repos/tehas-app/tehas-factory/pulls/9");
const ISSUE_PATCH: (&str, &str) = ("patch ", "/repos/tehas-app/tehas-factory/issues/9");

/// The agent's handle of the code host's writes, and change 9.
fn agent_writes(site: &AdapterSite) -> (Box<dyn tehas_ports::CodeHostWrites + '_>, ChangeNo) {
    let writes = site
        .code_host_writes(&Actor::Ours(Scope::Agent), Caller::new("law.agent"))
        .expect("the handle opens");
    (writes, ChangeNo::new(9).expect("a number"))
}

/// With issues write alone, the edit of a change's title goes once by the
/// pull request's route, takes GitHub's 403, and goes once more by the
/// issues route, which ends it: two writes, each under the scope word
/// `agent`, and the change's link answered.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn an_agents_edit_of_a_change_goes_by_the_issues_route_with_issues_write_alone() {
    let Road { site, gateway, .. } = &road(vec![
        json(200, &pull()),
        no_pull_write(),
        json(200, &issue_of_pull("law title", "open")),
    ]);
    let (mut writes, no) = agent_writes(site);
    let edited = writes.edit_change(no, Some("law title"), None, &MarkerEdit::default());
    let saw = String::from_utf8_lossy(&gateway.plain()).to_lowercase();
    let link = edited.unwrap_or_else(|e| panic!("the edit ended {e:?}, after {saw}"));
    assert_eq!(
        link.as_str(),
        "https://github.com/tehas-app/tehas-factory/pull/9"
    );
    assert_eq!(
        sent(&saw, PULL_PATCH.0, PULL_PATCH.1),
        1,
        "the pull route once: {saw}"
    );
    assert_eq!(
        sent(&saw, ISSUE_PATCH.0, ISSUE_PATCH.1),
        1,
        "the issues route once: {saw}"
    );
    assert_eq!(
        saw.matches("law title").count(),
        2,
        "the same title on both: {saw}"
    );
    assert!(
        saw.contains("tehas-port-method: code-host-writes.edit_change"),
        "{saw}"
    );
    assert_eq!(
        saw.matches("tehas-scope: agent\r\n").count(),
        saw.matches("tehas-scope: ").count(),
        "each request names the agent's word: {saw}"
    );
    assert!(!saw.contains("authorization"), "no token leaves: {saw}");
}

/// With issues write alone, the close of a change goes the same way: the
/// state once by the pull request's route, then once by the issues route.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn an_agents_close_of_a_change_goes_by_the_issues_route_with_issues_write_alone() {
    let Road { site, gateway, .. } = &road(vec![
        json(200, &pull()),
        no_pull_write(),
        json(200, &issue_of_pull("t", "closed")),
    ]);
    let (mut writes, no) = agent_writes(site);
    let closed = writes.close_change(no);
    let saw = String::from_utf8_lossy(&gateway.plain()).to_lowercase();
    assert!(closed.is_ok(), "the close ended {closed:?}, after {saw}");
    assert_eq!(
        sent(&saw, PULL_PATCH.0, PULL_PATCH.1),
        1,
        "the pull route once: {saw}"
    );
    assert_eq!(
        sent(&saw, ISSUE_PATCH.0, ISSUE_PATCH.1),
        1,
        "the issues route once: {saw}"
    );
    assert_eq!(saw.matches(r#""state":"closed""#).count(), 2, "{saw}");
    assert!(
        saw.contains("tehas-port-method: code-host-writes.close_change"),
        "{saw}"
    );
    assert!(!saw.contains("authorization"), "no token leaves: {saw}");
}

/// With pull requests write, the edit and the close go once each by the
/// pull request's route alone, as before.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn with_pull_requests_write_an_agents_edit_and_close_take_the_pull_route_alone() {
    let edited_pull = pull().replacen(r#""title":"t""#, r#""title":"law title""#, 1);
    let closed_pull = pull().replacen(r#""state":"open""#, r#""state":"closed""#, 1);
    let Road { site, gateway, .. } = &road(vec![
        json(200, &pull()),
        json(200, &edited_pull),
        json(200, &pull()),
        json(200, &closed_pull),
    ]);
    let (mut writes, no) = agent_writes(site);
    let edited = writes.edit_change(no, Some("law title"), None, &MarkerEdit::default());
    let closed = writes.close_change(no);
    let saw = String::from_utf8_lossy(&gateway.plain()).to_lowercase();
    assert!(edited.is_ok(), "the edit ended {edited:?}, after {saw}");
    assert!(closed.is_ok(), "the close ended {closed:?}, after {saw}");
    assert_eq!(
        sent(&saw, PULL_PATCH.0, PULL_PATCH.1),
        2,
        "one write each: {saw}"
    );
    assert_eq!(
        sent(&saw, ISSUE_PATCH.0, ISSUE_PATCH.1),
        0,
        "no issues route: {saw}"
    );
}

/// With issues write alone, the open of a change is refused at GitHub's
/// 403 to its one write, and no other route is taken.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn an_agents_open_of_a_change_is_refused_with_issues_write_alone() {
    const REPO_BODY: &str = r#"{"id":1,"name":"tehas-factory","full_name":"tehas-app/tehas-factory","html_url":"https://github.com/tehas-app/tehas-factory","owner":{"login":"tehas-app","id":2,"type":"Organization"},"default_branch":"main","private":false}"#;
    let Road { site, gateway, .. } =
        &road(vec![json(200, REPO_BODY), json(200, "[]"), no_pull_write()]);
    let (mut writes, _) = agent_writes(site);
    let new = NewChange {
        head: Branch::new("law-arm-entry").expect("a branch"),
        base: Branch::new("main").expect("a branch"),
        title: "Arm".into(),
        body: Body::Text("Arm the entry.".into()),
        draft: false,
        closes: vec![],
    };
    let opened = writes.open_change(&new);
    let saw = String::from_utf8_lossy(&gateway.plain()).to_lowercase();
    assert_eq!(opened, Err(Outcome::Forbidden), "after {saw}");
    assert_eq!(
        sent(&saw, "post ", "/repos/tehas-app/tehas-factory/pulls"),
        1,
        "the open's one write: {saw}"
    );
    assert!(!saw.contains("patch /"), "no other write: {saw}");
    assert!(!saw.contains("/issues"), "no issues route: {saw}");
}
