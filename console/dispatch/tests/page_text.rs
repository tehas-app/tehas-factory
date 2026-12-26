//! An issue of the queue's page and its text, to the decision. The open
//! item comes through the dispatcher's own caller socket, as the poll takes
//! its board from the operator, served from the ports' fake.

#[path = "common/credits.rs"]
mod case_credits;

use serde_json::json;
use std::sync::Arc;
use tehas_adapter_api::serve::Served;
use tehas_adapter_api::sockets::Socket;
use tehas_dispatch::read::board::{issue, Words};
use tehas_dispatch::read::queue_shapes::{self, Open};
use tehas_dispatch::snapshot::{View, Work};
use tehas_dispatch::{decide, Decision, Settings, Snapshot};
use tehas_ports::fake::{FakeSite, World};
use tehas_ports::{Actor, BoardAsk, Bound, Caller, Depth, Scope, Site, WorkItem};

/// The text of the issue: a host's approval starts its cycle, so under the
/// one driver the text carries the `pi-spec v1` block the driver reads.
const READ: &str = "Read the old export.\nWrite the new store.\n\n\
                    ```pi-spec v1\n{\"intent\":\"faster search\"}\n```";

fn page() -> Open {
    let marker = tehas_core::question::question_marker("park", 7, 1);
    Open {
        number: 7,
        labels: Vec::new(),
        node: json!({"title": "Faster search", "body": READ, "lastEditedAt": null,
            "editor": null, "rawBody": format!("{READ}\n\n{marker}"),
            // The site answered the queue's ask for the text's files: none.
            "attachments": []}),
    }
}

/// What a poll decides on the issue, with `sum` as the host's approval.
fn decided(o: &Open, sum: &str) -> Decision {
    let mut i = queue_shapes::issue(o);
    for k in ["park", "approval", "current"] {
        i.insert(k.into(), json!(null));
    }
    let snap = json!({"repo": "acme/widget", "control": {"labels": [], "events": []},
        "plan_open": [], "running": [], "ready": [], "blocked": [], "awaiting": [],
        "limit": {"state": "none"}, "endpoint": {}, "disk_kb": 40 * 1_048_576,
        "slice": {"show": {"FragmentPath": "/etc/systemd/system/tehas.slice",
                "ActiveState": "active", "MemoryMax": "21474836480"},
            "docker": "systemd 2", "cpus": "8", "root": "/sys/fs/cgroup", "scopes": {},
            "controllers": "cpuset cpu io memory hugetlb pids rdma misc",
            "pressure": "some avg10=0.00 avg60=0.00 avg300=0.00 total=0\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=0\n"},
        "now": 1_793_404_800, "hostname": "tehas-test", "bot_prs": [], "marked": [],
        "planning": [], "refresh_history": [], "leftovers": [], "asking": [], "owed": [],
        "plans": [], "refines": [], "refines_owed": [], "issues": {"7": i},
        "host_starts": [{"issue": 7, "at": 1_793_404_000, "body_sha256": sum,
            "title_sha256": null, "labels": []}]});
    let settings = json!({"TEHAS_REPO": "acme/widget",
        "TEHAS_ALLOWED_LABELERS": "alice", "TEHAS_MAX_CYCLES": 1,
        "TEHAS_BOT_LOGIN": "tehas-bot"});
    let settings = Settings::parse(&settings);
    let who = case_credits::Who {
        allowed: &settings.allowed,
        bot: &settings.bot_login,
        millwright: &settings.millwright,
    };
    let credits = case_credits::of_snapshot(&snap.to_string(), &who, &Default::default());
    decide(&Snapshot::parse(&snap), &settings, &credits, false)
}

fn sum(text: &str) -> String {
    tehas_core::sum::sha256_hex(text.as_bytes())
}

fn given(o: &Open) -> String {
    o.node["rawBody"].as_str().unwrap().to_string()
}

/// One line is logged, and nothing else is done.
fn waits(d: &Decision) {
    assert!(d.picked.is_empty(), "{:?}", d.log);
    assert!(d.actions.is_empty(), "{:?}", d.actions);
    let line = "wait #7: its text could not be read";
    assert_eq!(d.log, [line], "{:?}", d.log);
}

/// An open item of the ports' fake, its ticket and its blueprint one item,
/// read over the dispatcher's socket.
fn item() -> WorkItem {
    let fake = FakeSite::new(&World::new().ticket(7, |t| t.title("Faster search").text(READ)));
    let served = Served::temp(Arc::new(fake)).expect("the sockets bind");
    let site = served.site(Socket::Dispatch);
    let mut board = site
        .board(&Actor::Ours(Scope::Full), Caller::new("test"))
        .unwrap();
    let ask = BoardAsk::new(Depth::Cut { notes: 0 });
    let work = board.open_work(&ask, Bound::new(10).unwrap()).unwrap();
    work.items.items()[0].1.clone().unwrap()
}

fn mapped(item: &WorkItem) -> Open {
    let words = Words {
        repo: "acme/widget",
        who: &tehas_dispatch::read::who::Who::app("tehas-bot"),
        mark: &|_| "mark".to_string(),
    };
    issue(item, &words).unwrap()
}

#[test]
fn the_three_records_get_the_body_and_the_raw_text() {
    let o = page();
    let i = queue_shapes::issue(&o);
    for k in ["edit", "work", "view"] {
        assert_eq!(i[k]["body"], READ, "{k}");
        assert_eq!(i[k]["rawBody"], given(&o), "{k}");
    }
}

#[test]
fn the_three_records_lose_the_raw_text_when_the_page_has_none() {
    let mut o = page();
    for null in [true, false] {
        if null {
            o.node["rawBody"] = json!(null);
        } else {
            o.node.as_object_mut().unwrap().remove("rawBody");
        }
        let i = queue_shapes::issue(&o);
        for k in ["edit", "work", "view"] {
            assert_eq!(i[k].get("rawBody").and_then(|r| r.as_str()), None, "{k}");
        }
    }
}

/// The adapter would not give this pair. It tests which text the rule reads.
#[test]
fn the_host_check_reads_the_rendered_text() {
    let mut o = page();
    o.node["rawBody"] = json!(READ.replace('\n', "\r\n"));
    let d = decided(&o, &sum(READ));
    assert_eq!(d.picked, [7], "{:?}", d.log);
}

#[test]
fn the_host_check_reads_the_raw_text() {
    let o = page();
    let d = decided(&o, &sum(&given(&o)));
    assert_eq!(d.picked, [7], "{:?}", d.log);
}

#[test]
fn another_sum_starts_nothing() {
    let d = decided(&page(), &sum(READ));
    assert!(d.picked.is_empty(), "{:?}", d.log);
}

#[test]
fn the_host_start_waits_when_the_raw_text_is_gone() {
    for null in [true, false] {
        let mut o = page();
        let node = o.node.as_object_mut().unwrap();
        node.remove("rawBody");
        if null {
            node.insert("rawBody".into(), json!(null));
        }
        waits(&decided(&o, &sum(READ)));
    }
}

#[test]
fn the_mapped_item_waits_when_the_raw_key_is_gone() {
    let mut o = mapped(&item());
    assert_eq!(o.node["body"], READ);
    o.node.as_object_mut().unwrap().remove("rawBody");
    waits(&decided(&o, &sum(READ)));
}

#[test]
fn an_item_without_blueprints_maps_the_body_only() {
    let mut item = item();
    item.blueprints.clear();
    let o = mapped(&item);
    assert_eq!(o.node["body"], READ);
    assert!(o.node.get("rawBody").is_none(), "{}", o.node);
}

#[test]
fn an_item_without_blueprints_waits() {
    let mut item = item();
    item.blueprints.clear();
    waits(&decided(&mapped(&item), &sum(READ)));
}

/// The three records of the page's issue, and the decision's reading of them.
fn records_agree(o: &Open) {
    let i = queue_shapes::issue(o);
    for k in ["work", "view"] {
        assert_eq!(i[k].get("rawBody"), i["edit"].get("rawBody"), "{k}");
        assert_eq!(i[k].get("body"), i["edit"].get("body"), "{k}");
    }
    let snap = Snapshot::parse(&json!({"issues": {"7": i}}));
    let issue = &snap.issues[&7];
    let edit = issue.edit.as_ref().unwrap();
    let Some(Work::Issue(work)) = &issue.work else {
        panic!("{:?}", issue.work);
    };
    let Some(View::Read(view)) = &issue.view else {
        panic!("{:?}", issue.view);
    };
    assert_eq!(edit.body, work.body);
    assert_eq!(Some(edit.body_text()), view.body.as_deref());
}

#[test]
fn the_records_agree_and_carry_the_raw_text() {
    let o = page();
    records_agree(&o);
    assert_eq!(queue_shapes::issue(&o)["edit"]["rawBody"], given(&o));
}

#[test]
fn the_records_agree_on_an_empty_raw_text() {
    let mut o = page();
    o.node["rawBody"] = json!("");
    records_agree(&o);
    assert_eq!(queue_shapes::issue(&o)["edit"]["rawBody"], "");
}

#[test]
fn the_records_agree_without_the_raw_key() {
    let mut o = page();
    o.node.as_object_mut().unwrap().remove("rawBody");
    records_agree(&o);
    assert!(queue_shapes::issue(&o)["edit"]["rawBody"]
        .as_str()
        .is_none());
}

#[test]
fn the_records_agree_on_a_null_raw_text() {
    let mut o = page();
    o.node["rawBody"] = json!(null);
    records_agree(&o);
    assert!(queue_shapes::issue(&o)["edit"]["rawBody"]
        .as_str()
        .is_none());
}
