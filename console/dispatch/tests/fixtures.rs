//! The dispatcher's rules as fixtures: each case of a test/dispatch_*_test.sh
//! that decides something, ported with the same expectations. A suite is one
//! file in tests/fixtures/. Its cases start from the world test/dispatch_lib.sh's
//! reset() makes, and a few shorthands stand for its helpers.

use serde_json::{json, Map, Value};
use std::collections::BTreeSet;
use std::fs;
use tehas_core::credit::Credits;
use tehas_core::label_pins::GRANTING;
use tehas_core::question::box_line;

#[path = "common/credits.rs"]
mod case_credits;
#[path = "common/replies.rs"]
mod replies;
use tehas_dispatch::text::{body_sha256, plan_sum};
use tehas_dispatch::{decide, Action, PlanStep, Settings, Snapshot};

/// The lines a decision says the poll logs: its own, then the line each
/// action logs once it has worked, in order.
fn expected(decision: &Value) -> Vec<String> {
    let mut out: Vec<String> = decision
        .get("log")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect();
    for a in decision
        .get("actions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        for k in ["first", "log"] {
            if let Some(l) = a.get(k).and_then(Value::as_str) {
                out.push(l.to_string());
            }
        }
    }
    out
}

const GIB: u64 = 1_073_741_824;
/// The poll's clock: 2026-10-31T00:00:00Z.
const NOW: u64 = 1_793_404_800;
/// The text of a ready issue no case names: the block the lean driver reads.
const SPEC_BODY: &str = "Words.\n\n```pi-spec v1\n{\"intent\":\"faster search\"}\n```";
/// The plan text of the `planned` shorthand: a plan the one driver can read.
const PLAN_BODY: &str = "## Plan\n\n```pi-spec v1\n{\"intent\":\"faster search\"}\n```";

fn pressure(full: &str, some: &str) -> String {
    format!("some avg10=0.00 avg60={some} avg300=0.00 total=0\nfull avg10=0.00 avg60={full} avg300=0.00 total=0\n")
}

/// slice_child: one container in the slice.
fn scope(anon: u64, slab: u64, low: u64) -> Value {
    json!({
        "stat": format!("anon {anon}\nfile 0\nkernel {slab}\nkernel_stack 0\nshmem 0\nslab_reclaimable {slab}\nslab_unreclaimable 0\n"),
        "low": format!("{low}\n"),
    })
}

fn id(c: &str) -> String {
    c.repeat(64)
}

/// Objects merge key by key; anything else is replaced.
fn merge(a: &mut Value, b: &Value) {
    match (a, b) {
        (Value::Object(a), Value::Object(b)) => {
            for (k, v) in b {
                merge(a.entry(k.clone()).or_insert(Value::Null), v);
            }
        }
        (a, b) => *a = b.clone(),
    }
}

fn ready_event(by: &str, at: Option<&str>) -> Value {
    let mut e =
        json!({"event": "labeled", "label": {"name": "tehas:ready"}, "actor": {"login": by}});
    if let Some(at) = at {
        e["created_at"] = json!(at);
    }
    e
}

/// The shorthands of a case, written into its snapshot. `case` names it in
/// the message of a fixture that asks for something it does not hold.
fn expand(c: &Value, snap: &mut Value) {
    let name = c["case"].as_str().unwrap_or("?");
    let issues = |snap: &mut Value| -> Map<String, Value> {
        snap["issues"].as_object().cloned().unwrap_or_default()
    };
    // ready_n: "7", 8: the queue as ready() writes it, each labelled by alice.
    if let Some(list) = c.get("ready_n").and_then(Value::as_array) {
        let mut ready = Vec::new();
        let mut is = issues(snap);
        for n in list {
            let n = n
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| n.to_string());
            let num: u64 = n.parse().unwrap();
            ready.push(json!({"number": num, "labels": [{"name": "tehas:ready"}]}));
            is.insert(
                num.to_string(),
                json!({"events": [ready_event("alice", None)]}),
            );
        }
        snap["ready"] = json!(ready);
        snap["issues"] = Value::Object(is);
    }
    // queue: "7", "9 tehas:lean": each labelled tehas:ready by alice at
    // 2026-10-01T00:00:00Z, with the labels named after the number.
    if let Some(list) = c.get("queue").and_then(Value::as_array) {
        let mut ready = Vec::new();
        let mut is = issues(snap);
        for arg in list {
            let arg = arg
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| arg.to_string());
            let mut w = arg.split(' ');
            let num: u64 = w.next().unwrap().parse().unwrap();
            let mut labels = vec![json!({"name": "tehas:ready"})];
            labels.extend(w.map(|l| json!({"name": l})));
            ready.push(json!({"number": num, "labels": labels}));
            is.insert(
                num.to_string(),
                json!({"events": [ready_event("alice", Some("2026-10-01T00:00:00Z"))]}),
            );
        }
        snap["ready"] = json!(ready);
        snap["issues"] = Value::Object(is);
    }
    // label_events: tehas:ready by alice, then each label in turn, a minute
    // apart; "-<label>=<login>" takes it off.
    if let Some(m) = c.get("label_events").and_then(Value::as_object) {
        let mut is = issues(snap);
        for (n, list) in m {
            let mut ev = vec![ready_event("alice", Some("2026-10-01T00:00:00Z"))];
            for (k, l) in list.as_array().unwrap().iter().enumerate() {
                let l = l.as_str().unwrap();
                let (kind, l) = match l.strip_prefix('-') {
                    Some(r) => ("unlabeled", r),
                    None => ("labeled", l),
                };
                let (label, who) = l.split_once('=').unwrap();
                let actor = if who.is_empty() {
                    Value::Null
                } else {
                    json!({"login": who})
                };
                ev.push(
                    json!({"event": kind, "label": {"name": label}, "actor": actor,
                               "created_at": format!("2026-10-01T00:0{}:00Z", k + 1)}),
                );
            }
            let mut i = is.get(n).cloned().unwrap_or_else(|| json!({}));
            i["events"] = json!(ev);
            is.insert(n.clone(), i);
        }
        snap["issues"] = Value::Object(is);
    }
    // ready_at: tehas:ready applied by <login> at <time> is the issue's only
    // event.
    if let Some(m) = c.get("ready_at").and_then(Value::as_object) {
        let mut is = issues(snap);
        for (n, x) in m {
            let mut i = is.get(n).cloned().unwrap_or_else(|| json!({}));
            i["events"] = json!([ready_event(x[0].as_str().unwrap(), x[1].as_str())]);
            is.insert(n.clone(), i);
        }
        snap["issues"] = Value::Object(is);
    }
    // blocked_by: tehas:blocked by that account is the issue's only event.
    if let Some(m) = c.get("blocked_by").and_then(Value::as_object) {
        let mut is = issues(snap);
        for (n, who) in m {
            let mut i = is.get(n).cloned().unwrap_or_else(|| json!({}));
            i["events"] = json!([{"event": "labeled", "label": {"name": "tehas:blocked"},
                "actor": {"login": who}, "created_at": "2026-10-01T00:01:00Z"}]);
            is.insert(n.clone(), i);
        }
        snap["issues"] = Value::Object(is);
    }
    // planned: a plan with no open points written onto the issue, as the poll
    // that ended its session leaves it: {by}'s tehas:plan, the bot's rename
    // and tehas:ready, the plan's text, and the record of its start.
    if let Some(m) = c.get("planned").and_then(Value::as_object) {
        let mut is = issues(snap);
        for (n, x) in m {
            let by = x["by"].as_str().unwrap();
            let text = json!({"title": "feat: the plan", "body": PLAN_BODY});
            let i = is.entry(n.clone()).or_insert_with(|| json!({}));
            i["events"] = json!([
                {"event": "labeled", "label": {"name": "tehas:plan"}, "actor": {"login": by},
                 "created_at": "2026-10-01T00:00:00Z"},
                {"event": "unlabeled", "label": {"name": "tehas:plan"}, "actor": {"login": "tehas-bot"},
                 "created_at": "2026-10-01T00:00:10Z"},
                {"event": "renamed", "actor": {"login": "tehas-bot"},
                 "created_at": "2026-10-01T00:20:00Z"},
                ready_event("tehas-bot", Some("2026-10-01T00:20:01Z")),
            ]);
            i["edit"] = json!({"title": text["title"], "body": text["body"],
                "lastEditedAt": "2026-10-01T00:20:00Z", "editor": {"login": "tehas-bot"}});
            i["plan_start"] =
                json!({"by": by, "sum": plan_sum(&text), "event": format!("LE_{n}_0")});
        }
        snap["issues"] = Value::Object(is);
    }
    // notes: an issue's comments as bnote writes them, [id 10-59, author,
    // body, editor]: written at second <id>, edited by <editor> when named.
    if let Some(m) = c.get("notes").and_then(Value::as_object) {
        let mut is = issues(snap);
        for (n, list) in m {
            let nodes: Vec<Value> = list
                .as_array()
                .unwrap()
                .iter()
                .map(|x| {
                    let ed = x.get(3).and_then(Value::as_str).unwrap_or("");
                    json!({"databaseId": x[0], "author": {"login": x[1]}, "body": x[2],
                        "createdAt": format!("2026-10-01T01:00:{}Z", x[0]),
                        "lastEditedAt": if ed.is_empty() { Value::Null } else { json!("2026-10-01T02:00:00Z") },
                        "editor": if ed.is_empty() { Value::Null } else { json!({"login": ed}) }})
                })
                .collect();
            let mut i = is.get(n).cloned().unwrap_or_else(|| json!({}));
            i["comments"] =
                json!({"data": {"repository": {"issue": {"comments": {"nodes": nodes}}}}});
            is.insert(n.clone(), i);
        }
        snap["issues"] = Value::Object(is);
    }
    // states: the states GitHub gives the blockers an issue names.
    if let Some(m) = c.get("states").and_then(Value::as_object) {
        let mut is = issues(snap);
        for (n, st) in m {
            let mut i = is.get(n).cloned().unwrap_or_else(|| json!({}));
            i["blockers"] = st.clone();
            is.insert(n.clone(), i);
        }
        snap["issues"] = Value::Object(is);
    }
    // hold: cycles that hold their lock.
    if let Some(list) = c.get("hold").and_then(Value::as_array) {
        let mut running = snap["running"].as_array().cloned().unwrap_or_default();
        running.extend(list.iter().map(|n| json!({"issue": n, "how": "approved"})));
        snap["running"] = json!(running);
    }
    // other: a container in the slice that is no cycle's, using the bytes.
    if let Some(b) = c.get("other").and_then(Value::as_u64) {
        snap["slice"]["scopes"][format!("docker-{}.scope", id("d"))] = scope(b, 0, 2 * GIB);
    }
    // cid: a running cycle's container: [issue, id character, bytes used].
    if let Some(list) = c.get("cid").and_then(Value::as_array) {
        for x in list {
            let (ch, b) = (x[1].as_str().unwrap(), x[2].as_u64().unwrap());
            snap["slice"]["scopes"][format!("docker-{}.scope", id(ch))] = scope(b, 0, 2 * GIB);
            let mut cids = snap["slice"]["cids"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            cids.push(json!(id(ch)));
            snap["slice"]["cids"] = json!(cids);
        }
    }
    // children: containers in the slice, [id character, anon, slab, low]
    // as slice_child writes them.
    if let Some(list) = c.get("children").and_then(Value::as_array) {
        for x in list {
            let (ch, anon, slab, low) = (
                x[0].as_str().unwrap(),
                x[1].as_u64().unwrap(),
                x[2].as_u64().unwrap(),
                x[3].as_u64().unwrap(),
            );
            snap["slice"]["scopes"][format!("docker-{}.scope", id(ch))] = scope(anon, slab, low);
        }
    }
    // slice_state: full avg60 and some avg60 of the slice's pressure.
    if let Some(p) = c.get("slice_state").and_then(Value::as_array) {
        snap["slice"]["pressure"] = json!(pressure(
            p[0].as_str().unwrap(),
            p.get(1).and_then(Value::as_str).unwrap_or("0.00")
        ));
    }
    // max: the slice's MemoryMax in bytes.
    if let Some(m) = c.get("max").and_then(Value::as_u64) {
        snap["slice"]["show"]["MemoryMax"] = json!(m.to_string());
    }
    // no_slice: the root step was never run.
    if c.get("no_slice") == Some(&json!(true)) {
        snap["slice"]["show"] =
            json!({"FragmentPath": "", "ActiveState": "inactive", "MemoryMax": "infinity"});
    }
    // work: what the site answers for the issue, over an open one.
    // body: the body of the edit record, the text an approval binds. spec: the
    // same field, named for the pi-spec v1 block a lean case puts in the body.
    for (key, field) in [("work", "work"), ("body", "edit"), ("spec", "edit")] {
        if let Some(m) = c.get(key).and_then(Value::as_object) {
            let mut is = issues(snap);
            for (n, x) in m {
                let i = is.entry(n.clone()).or_insert_with(|| json!({}));
                let mut v = if key == "work" {
                    json!({"number": n.parse::<u64>().unwrap(), "state": "open"})
                } else {
                    json!({"lastEditedAt": null, "editor": null})
                };
                if key == "work" {
                    merge(&mut v, x);
                } else {
                    v["body"] = x.clone();
                }
                i[field] = v;
            }
            snap["issues"] = Value::Object(is);
        }
    }
    // approved: the approval of the issue's latest start, as `past` writes
    // it: {by, at, body, how}. Its proof is the one the claim gives a
    // person's row (`event`) unless the case says otherwise: null for a row
    // of no proof, which is no base. `used_by` is the attempt the row
    // started, as the park of a retry names it.
    if let Some(m) = c.get("approved").and_then(Value::as_object) {
        let mut is = issues(snap);
        for (n, x) in m {
            let sum = body_sha256(&json!({"body": x["body"]}));
            let mut base = json!({"at": x["at"], "by": x["by"], "how": x.get("how").unwrap_or(&json!("approved")), "body_sha256": sum});
            match x.get("proof") {
                None => base["proof"] = json!("event"),
                // A row of no proof says so with an explicit null, so that
                // the world's default for an unmarked row cannot fill it.
                Some(Value::Null) => base["proof"] = Value::Null,
                Some(t) => base["proof"] = t.clone(),
            }
            if let Some(u) = x.get("used_by") {
                if !u.is_null() {
                    base["used_by"] = u.clone();
                }
            }
            if let Some(r) = x.get("rests_on") {
                if !r.is_null() {
                    base["rests_on"] = r.clone();
                }
            }
            let i = is.entry(n.clone()).or_insert_with(|| json!({}));
            i["approval"] = base;
        }
        snap["issues"] = Value::Object(is);
    }
    // parked: the park on record, {reason, body, told, retries, question},
    // the question 4001 unless one is given (null for none).
    if let Some(m) = c.get("parked").and_then(Value::as_object) {
        let mut is = issues(snap);
        for (n, x) in m {
            let told = x.get("told") == Some(&json!(true));
            let park = json!({"reason": x.get("reason").unwrap_or(&json!("intent-park")),
                "body_sha256": body_sha256(&json!({"body": x["body"]})),
                "retries": x.get("retries").unwrap_or(&json!(0)),
                "question": x.get("question").unwrap_or(&json!("4001")),
                "told_at": if told { json!("2026-10-01T03:00:00Z") } else { Value::Null }});
            let i = is.entry(n.clone()).or_insert_with(|| json!({}));
            i["park"] = park;
            // The default question is unticked, as dispatch_lib.sh's parked
            // leaves it. A case that names its question gives its comments.
            if x.get("question").is_none() && i.get("comments").is_none() {
                i["comments"] =
                    json!({"data": {"repository": {"issue": {"comments": {"nodes": []}}}}});
            }
        }
        snap["issues"] = Value::Object(is);
    }
    // world "parked": issue 7 is parked with the question 4001 on record,
    // and nothing is queued (dispatch_lib.sh's parked).
    if c.get("world") == Some(&json!("parked")) {
        snap["ready"] = json!([]);
        if c.pointer("/snapshot/asking").is_none() {
            snap["asking"] = json!([{"number": 7, "labels": [{"name": "needs-human-attention"}, {"name": "tehas:question"}]}]);
        }
        let mut is = issues(snap);
        let i = is.entry("7".to_string()).or_insert_with(|| json!({}));
        if i.get("question").is_none() {
            i["question"] = json!({"plan": null, "id": "4001", "kind": "park"});
        }
        snap["issues"] = Value::Object(is);
    }
    // park_q: [retry box, alone box, leave box, editor, later comments]: a
    // comment posted before #1492, with the old labels the readers still take;
    // test/dispatch_lib.sh writes the new ones. The
    // comments of #7 as comments 7 "$(park_body ...)" writes them. Every box
    // is named: the reader is given no way to guess which of the five a case
    // meant, and a case that leaves one out is a fixture error, not a body
    // with a different shape.
    // A planning session on record always says when it was opened, at the
    // first second of 2026 unless the case names a time, and the poll reads
    // the label events of its issue: none unless the case gives some.
    for i in snap["issues"]
        .as_object_mut()
        .into_iter()
        .flat_map(|m| m.values_mut())
    {
        if let Some(Value::Object(p)) = i.pointer_mut("/question/plan") {
            p.entry("opened_at").or_insert(json!(1767225600));
            if i.get("events").is_none() {
                i["events"] = json!([]);
            }
        }
    }
    // asked: {n: [body, editor, later comments]}: the same for any body.
    let mut asked: Vec<(String, Value)> = Vec::new();
    if let Some(x) = c.get("park_q").and_then(Value::as_array) {
        let box_of = |k: usize| {
            x.get(k)
                .and_then(Value::as_str)
                .unwrap_or_else(|| panic!("park_q of {name}: slot {k} is not a box"))
        };
        let body = format!(
            "Tehas cycle stopped.\n\n{}\n{}\n{}\n\nTick one box.\n\n<!-- tehas:question kind=park issue=7 turn=1 -->",
            box_line(tehas_core::question::OLD_BOX_CLEAN, box_of(0) == "x"),
            box_line(tehas_core::question::OLD_BOX_ALONE, box_of(1) == "x"),
            box_line("Leave it parked", box_of(2) == "x"),
        );
        let ed = x.get(3).cloned().unwrap_or(json!(""));
        let after = x.get(4).cloned().unwrap_or(json!([]));
        asked.push(("7".into(), json!([body, ed, after])));
    }
    if let Some(m) = c.get("asked").and_then(Value::as_object) {
        asked.extend(m.iter().map(|(k, v)| (k.clone(), v.clone())));
    }
    if !asked.is_empty() {
        let mut is = issues(snap);
        for (n, x) in asked {
            // A box ticked is answered now by a reply of its editor (#2782).
            let later = x
                .get(2)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let (unticked, later, answered) = replies::as_reply(
                x[0].as_str().unwrap_or(""),
                x[1].as_str().unwrap_or(""),
                None,
                later,
            );
            let ed = if answered {
                ""
            } else {
                x[1].as_str().unwrap_or("")
            };
            let body = if answered {
                json!(unticked)
            } else {
                x[0].clone()
            };
            let mut nodes = vec![
                json!({"databaseId": 4001, "author": {"login": "tehas-bot"}, "body": body,
                "createdAt": "2026-01-01T00:00:00Z",
                "lastEditedAt": if ed.is_empty() { Value::Null } else { json!("2026-01-01T01:00:00Z") },
                "editor": if ed.is_empty() { Value::Null } else { json!({"login": ed}) }}),
            ];
            // held_edits: the question's userContentEdits.
            if let Some(h) = c.get("held_edits") {
                nodes[0]["userContentEdits"] = h.clone();
            }
            // question_author: who GraphQL says wrote the question.
            if let Some(a) = c.get("question_author") {
                nodes[0]["author"] = a.clone();
            }
            nodes.extend(later);
            let i = is.entry(&n).or_insert_with(|| json!({}));
            i["comments"] =
                json!({"data": {"repository": {"issue": {"comments": {"nodes": nodes}}}}});
        }
        snap["issues"] = Value::Object(is);
    }
    // An issue that asks a question has an entry, so it gets the defaults.
    let asking: Vec<u64> = snap["asking"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| i["number"].as_u64())
        .collect();
    let mut is = issues(snap);
    for n in asking {
        let i = is.entry(n.to_string()).or_insert_with(|| json!({}));
        if i.get("events").is_none() {
            i["events"] = json!([ready_event("alice", None)]);
        }
    }
    snap["issues"] = Value::Object(is);
    // What the site answers for an issue marked tehas:running: open, and
    // carrying the mark.
    let marked: Vec<u64> = snap["marked"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| i["number"].as_u64())
        .collect();
    let mut is = issues(snap);
    for n in marked {
        let i = is.entry(n.to_string()).or_insert_with(|| json!({}));
        if i.get("work").is_none() {
            i["work"] =
                json!({"number": n, "state": "open", "labels": [{"name": "tehas:running"}]});
        }
    }
    // A running cycle's issue is open unless a case says more.
    for r in snap["running"].as_array().cloned().unwrap_or_default() {
        if let Some(n) = r["issue"].as_u64() {
            is.entry(n.to_string()).or_insert_with(|| json!({}));
        }
    }
    snap["issues"] = Value::Object(is);
    // The defaults of every issue the queue names: labelled by alice, an open
    // issue, nothing edited, no pull request.
    let numbers: Vec<u64> = ["ready", "blocked"]
        .iter()
        .flat_map(|k| snap[*k].as_array().cloned().unwrap_or_default())
        .filter_map(|i| {
            i["number"]
                .as_u64()
                .or_else(|| i["number"].as_str()?.parse().ok())
        })
        .collect();
    let mut is = issues(snap);
    for n in numbers {
        let i = is.entry(n.to_string()).or_insert_with(|| json!({}));
        if i.get("events").is_none() {
            i["events"] = json!([ready_event("alice", None)]);
        }
    }
    for (n, i) in is.iter_mut() {
        // A case that means an issue with no text at all, as the loader's
        // "nobody" worlds test, says so with `nobody`: the site then holds
        // no body, and the record reads as missing.
        let nobody = c.get("nobody") == Some(&json!(true));
        let body = if nobody {
            json!({"lastEditedAt": null, "editor": null})
        } else {
            json!({"body": SPEC_BODY, "lastEditedAt": null, "editor": null})
        };
        let defaults = json!({
            // The text of a queued issue no case names: the site holds the
            // one `pi-spec v1` block the release's one driver needs. A case
            // that means another text names it with `body`, `spec` or `work`.
            "edit": body,
            "work": {"number": n.parse::<u64>().unwrap(), "state": "open"},
            "prs": [],
            "comments": {"failed": true},
            "park": null,
            "approval": null,
            "current": null,
            "refresh_said": "",
        });
        for (k, v) in defaults.as_object().unwrap() {
            if i.get(k).is_none() {
                i[k] = v.clone();
            }
        }
    }
    snap["issues"] = Value::Object(is);
}

/// `want` is a part of `got`: every key of an object, every item of a list
/// in order.
fn within(want: &Value, got: &Value) -> bool {
    match (want, got) {
        (Value::Object(w), Value::Object(g)) => w
            .iter()
            .all(|(k, v)| g.get(k).is_some_and(|x| within(v, x))),
        _ => want == got,
    }
}

/// Who credits each approval of a case, its settings' accounts allowed.
/// `carried_unknown` names the issues whose labels were not read whole,
/// `history_cut` those whose label history was cut at the bound, and
/// `marks_unread` says the repository's labels could not be read.
fn credits(case: &str, snap: &str, settings: &Settings) -> Credits {
    let case: Value = serde_json::from_str(case).unwrap();
    let numbers = |key: &str| -> Vec<u64> {
        case.get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_u64)
            .collect()
    };
    let (carried, cut) = (numbers("carried_unknown"), numbers("history_cut"));
    case_credits::of_snapshot(
        snap,
        &case_credits::Who {
            allowed: &settings.allowed,
            bot: &settings.bot_login,
            millwright: &settings.millwright,
        },
        &case_credits::Short {
            carried: &carried,
            cut: &cut,
            marks: case.get("marks_unread") == Some(&json!(true)),
        },
    )
}

/// The settings and the snapshot of a case of `suite`, over the world of
/// reset(): one issue, #7, labelled tehas:ready by alice; one
/// slot; a slice of 20 GiB with nothing in it; 40 GB of disk.
fn world_of(suite: &Value, c: &Value) -> (Value, Value) {
    let mut settings = json!({
        "TEHAS_REPO": "acme/widget",
        "TEHAS_ALLOWED_LABELERS": "alice", "TEHAS_MAX_CYCLES": 1,
        "TEHAS_BOT_LOGIN": "tehas-bot",
    });
    let mut snap = json!({
        "repo": "acme/widget",
        "plan_open": [],
        "running": [],
        "ready": [{"number": 7, "labels": [{"name": "tehas:ready"}]}],
        "blocked": [],
        "awaiting": [],
        "limit": {"state": "none"},
        "slice": {
            "show": {"FragmentPath": "/etc/systemd/system/tehas.slice", "ActiveState": "active",
                     "MemoryMax": (20 * GIB).to_string()},
            "docker": "systemd 2",
            "controllers": "cpuset cpu io memory hugetlb pids rdma misc",
            "cpus": "8",
            "root": "/sys/fs/cgroup",
            "scopes": {},
            "pressure": pressure("0.00", "0.00"),
        },
        "endpoint": {},
        "disk_kb": 40 * 1_048_576,
        "issues": {},
        "now": NOW,
        "hostname": "tehas-test",
        "bot_prs": [],
        "marked": [],
        "planning": [],
        "refresh_history": [],
        "leftovers": [],
        "asking": [],
        "owed": [],
        "plans": [],
        "refines": [],
    });
    // A suite's own settings, under each case's.
    if let Some(s) = suite.get("settings") {
        merge(&mut settings, s);
    }
    if let Some(s) = c.get("settings") {
        merge(&mut settings, s);
    }
    if let Some(s) = c.get("snapshot") {
        merge(&mut snap, s);
    }
    expand(c, &mut snap);
    if let Some(s) = c.get("after") {
        merge(&mut snap, s);
    }
    // `rawBody` is the issue's text as GitHub gives it. A record that a
    // case gives none has its body as it is, or the empty text.
    let issues = snap["issues"].as_object_mut().into_iter().flatten();
    for (_, i) in issues {
        for k in ["edit", "work", "view"] {
            let Some(r) = i.get_mut(k).and_then(Value::as_object_mut) else {
                continue;
            };
            if r.is_empty() || r.get("failed") == Some(&json!(true)) {
                continue;
            }
            let body = r.get("body").filter(|b| !b.is_null());
            let body = body.cloned().unwrap_or_else(|| json!(""));
            r.entry("rawBody").or_insert(body);
            // The site's word on the files of the text, as the queue
            // read stamps it: the fixture world lists what its text
            // links. A case may stamp its own, null included.
            if k == "work" && !r.contains_key("attachments") {
                let raw = r.get("rawBody").and_then(Value::as_str).unwrap_or("");
                r.insert(
                    "attachments".into(),
                    json!(tehas_dispatch::text::link_list(raw)),
                );
            }
        }
    }
    // drop: facts the snapshot lacks, as dotted paths.
    for path in c
        .get("drop")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let keys: Vec<&str> = path.as_str().unwrap().split('.').collect();
        let (last, up) = keys.split_last().unwrap();
        let mut at = &mut snap;
        for k in up {
            at = &mut at[*k];
        }
        at.as_object_mut().unwrap().remove(*last);
    }
    // A row an issue carries as its approval is a row the claim put
    // into the store: it holds the proof of the event that credited its
    // account, and a row of the host holds the host's proof. A case that
    // means a row of no proof says so with `"proof": null`. Rows the
    // `approved` shorthand writes already carry their proof. The root a
    // derived row rests on reads with its own proof. The row names the driver
    // of its start too, as every claim since 2.4 does: a case that means an
    // older row says so with `"driver": null`.
    if let Some(issues) = snap.get_mut("issues").and_then(Value::as_object_mut) {
        for (_, i) in issues.iter_mut() {
            if let Some(a) = i.get_mut("approval").and_then(Value::as_object_mut) {
                if !a.contains_key("proof") {
                    let host = a.get("how").and_then(Value::as_str) == Some("host");
                    a.insert("proof".into(), json!(if host { "host" } else { "event" }));
                }
                a.entry("driver").or_insert_with(|| json!("lean"));
                if let Some(r) = a.get_mut("rests_on").and_then(Value::as_object_mut) {
                    if !r.contains_key("proof") {
                        let host = r.get("how").and_then(Value::as_str) == Some("host");
                        r.insert("proof".into(), json!(if host { "host" } else { "event" }));
                    }
                }
            }
        }
    }
    (settings, snap)
}

/// What a dry poll keeps to itself of the poll `real` on the same facts. It says
/// each action in the words of the action, or in the rule's own with its comment;
/// it does none; and it decides the same ones, in the same order.
fn unsaid(real: &tehas_dispatch::Decision, dry: &tehas_dispatch::Decision) -> Vec<String> {
    let mut bad = Vec::new();
    // Only a dry poll goes without the count for the demand's file, which is the
    // host's own.
    let of_demand = |a: &&Action| !matches!(a, Action::RefreshHeld(_) | Action::BranchNote(_));
    let did: Vec<&Action> = real.actions.iter().filter(of_demand).collect();
    let said: Vec<&Action> = dry.would.iter().filter(of_demand).collect();
    if did != said {
        bad.push(format!(
            "a dry poll says {said:?} of a poll that does {did:?}"
        ));
    }
    if !dry.actions.is_empty() || dry.plan.iter().any(|s| matches!(s, PlanStep::Act(_))) {
        bad.push(format!("a dry poll does {:?}", dry.actions));
    }
    // The finish step writes a report anew when there is one (poll.rs, `report_again`).
    if dry.report.is_some() {
        bad.push(format!(
            "a dry poll has a report to write: {:?}",
            dry.report
        ));
    }
    // Of each act its own lines, once each, or a rule's words and what they leave.
    let mut said: Vec<Vec<&str>> = vec![Vec::new(); dry.would.len()];
    for step in &dry.plan {
        if let PlanStep::Would(line, act) = step {
            said[*act].push(&dry.log[*line]);
        }
    }
    for (action, said) in dry.would.iter().zip(said) {
        let is_ruled = |words: &&str| said == action.would_as(words.to_string());
        if said != action.would() && !said.first().is_some_and(is_ruled) {
            bad.push(format!("a dry poll says {said:?} of {action:?}"));
        }
    }
    bad
}

/// The reasons of the refreshes that a real poll dropped, in its record of starts,
/// with every issue of the case in the start order: the poll asks a dry one beside
/// it for them. Each has the words with which the refresh was dropped.
fn dropped(snap: &str, settings: &Settings, credits: &Credits, bad: &mut Vec<String>) -> usize {
    let mut snap: Value = serde_json::from_str(snap).unwrap();
    let known = snap["issues"].as_object();
    let all = known.into_iter().flat_map(|m| m.keys());
    let all: Vec<u64> = all.filter_map(|n| n.parse().ok()).collect();
    snap["order"] = json!({"state": "ok", "issues": all, "only": false});
    let d = decide(&Snapshot::parse(&snap), settings, credits, false);
    let record = json!(d.starts.written(""));
    let mut found = 0;
    for line in &d.log {
        let Some((n, why)) = line
            .strip_prefix("drop the refresh of #")
            .and_then(|rest| rest.split_once(": "))
        else {
            continue;
        };
        let issues = record["issues"].as_array().unwrap();
        let of = issues
            .iter()
            .find(|v| v["issue"].as_u64() == n.parse().ok());
        let text = of.and_then(|v| v["reason"]["text"].as_str()).unwrap_or("");
        found += usize::from(text == format!("its refresh was dropped: {why}"));
        if text.contains("logs no line") {
            bad.push(format!(
                "the dropped refresh of #{n} ({why}) has the reason: {text}"
            ));
        }
    }
    found
}

fn run_suite(name: &str) {
    let path = format!("{}/tests/fixtures/{name}.json", env!("CARGO_MANIFEST_DIR"));
    let suite: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap())
        .unwrap_or_else(|e| panic!("{path}: {e}"));
    let mut failures = Vec::new();
    let mut told = 0;
    for c in suite["cases"].as_array().unwrap() {
        let name = c["case"].as_str().unwrap();
        let (settings, snap) = world_of(&suite, c);
        let dry = c.get("dry") == Some(&json!(true));
        let settings = Settings::parse(&settings);
        let credited = credits(&c.to_string(), &snap.to_string(), &settings);
        let d = decide(&Snapshot::parse(&snap), &settings, &credited, dry);
        let other = decide(&Snapshot::parse(&snap), &settings, &credited, !dry);
        let actions: Vec<Value> = d.actions.iter().map(Value::from).collect();
        let e = &c["expect"];
        let mut bad = match dry {
            true => unsaid(&other, &d),
            false => unsaid(&d, &other),
        };
        told += dropped(&snap.to_string(), &settings, &credited, &mut bad);
        let log = expected(&json!({"log": d.log, "actions": actions})).join("\n");
        if let Some(x) = e.get("exit") {
            if x != &json!(d.exit) {
                bad.push(format!("exit {} not {x}", d.exit));
            }
        }
        if let Some(x) = e.get("picked") {
            if x != &json!(d.picked) {
                bad.push(format!("picked {:?} not {x}", d.picked));
            }
        }
        for x in e.get("log").and_then(Value::as_array).into_iter().flatten() {
            if !log.contains(x.as_str().unwrap()) {
                bad.push(format!("the log lacks {x}"));
            }
        }
        for x in e
            .get("log_lacks")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if log.contains(x.as_str().unwrap()) {
                bad.push(format!("the log has {x}"));
            }
        }
        if let Some(x) = e.get("log_count") {
            for (line, n) in x.as_object().unwrap() {
                let got = d.log.iter().filter(|l| l.contains(line.as_str())).count();
                if json!(got) != *n {
                    bad.push(format!("{line:?} logged {got} times, not {n}"));
                }
            }
        }
        // waits: the issues whose one wait line says their text could not be
        // read.
        for n in e
            .get("waits")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let parts = ["wait", "its text could not be read"];
            let said =
                |l: &&String| l.contains(&format!("#{n}")) && parts.iter().all(|p| l.contains(p));
            let got = d.log.iter().filter(said).count();
            if got != 1 {
                bad.push(format!("{got} lines for the text of #{n}, not 1"));
            }
            let any = format!("wait #{n}: ");
            let got = d.log.iter().filter(|l| l.starts_with(&any)).count();
            if got != 1 {
                bad.push(format!("{got} wait lines for #{n}, not 1"));
            }
        }
        // lines: lines the poll logs as they are, each once.
        for x in e
            .get("lines")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let got = d.log.iter().filter(|l| x == &json!(l)).count();
            if got != 1 {
                bad.push(format!("the line {x} is logged {got} times, not 1"));
            }
        }
        // page: what the snapshot holds at a pointer; page_lacks: the
        // pointers it has nothing at.
        for (at, x) in e
            .get("page")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            if snap.pointer(at) != Some(x) {
                bad.push(format!("{at} is {:?}, not {x}", snap.pointer(at)));
            }
        }
        for at in e
            .get("page_lacks")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if let Some(x) = snap.pointer(at.as_str().unwrap()) {
                bad.push(format!("{at} is {x}"));
            }
        }
        // apply takes a decision's starts as one run, as start_cycles is
        // called once: no other action stands between two of them.
        let starts: Vec<usize> = (0..actions.len())
            .filter(|&i| actions[i].get("start").is_some())
            .collect();
        if starts.windows(2).any(|w| w[1] != w[0] + 1) {
            bad.push(format!("starts not side by side: {:?}", actions));
        }
        for x in e
            .get("actions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if !actions.iter().any(|a| within(x, a)) {
                bad.push(format!("no action {x}"));
            }
        }
        for x in e
            .get("no_actions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if actions.iter().any(|a| within(x, a)) {
                bad.push(format!("an action {x}"));
            }
        }
        // action_count: how many actions carry each key.
        if let Some(x) = e.get("action_count") {
            for (k, n) in x.as_object().unwrap() {
                let got = actions.iter().filter(|a| a.get(k).is_some()).count();
                if json!(got) != *n {
                    bad.push(format!("{got} actions with {k:?}, not {n}"));
                }
            }
        }
        if e.get("nothing") == Some(&json!(true)) && !actions.is_empty() {
            bad.push(format!("actions {:?}", actions));
        }
        if let Some(x) = e.get("report") {
            let ok = match (x, &d.report) {
                (Value::Null, None) => true,
                (x, Some(r)) => within(x, &json!(r.written(None))),
                _ => false,
            };
            if !ok {
                bad.push(format!("report {:?} not {x}", d.report));
            }
        }
        let demand = d.demand.as_ref().map(Value::from);
        if e.get("no_demand") == Some(&json!(true)) && demand.is_some() {
            bad.push(format!("demand {demand:?}"));
        }
        if let Some(x) = e.get("demand_is") {
            if demand.as_ref() != Some(x) {
                bad.push(format!("demand {demand:?} not {x}"));
            }
        }
        for x in e
            .get("report_lacks")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if d.report
                .as_ref()
                .is_some_and(|r| json!(r.written(None)).get(x.as_str().unwrap()).is_some())
            {
                bad.push(format!("the report has {x}"));
            }
        }
        for x in e
            .get("demand_lacks")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let k = x.as_str().unwrap();
            if demand.as_ref().is_some_and(|v| v.get(k).is_some()) {
                bad.push(format!("demand {demand:?} has {k}"));
            }
        }
        if let Some(x) = e.get("demand") {
            let ok = match (x, &demand) {
                (Value::Null, Some(Value::Null)) => true,
                (x, Some(r)) if !x.is_null() => within(x, r),
                _ => false,
            };
            if !ok {
                bad.push(format!("demand {demand:?} not {x}"));
            }
        }
        // agree: the law of #5713, that the demand counts what the start
        // path starts. With room for every issue, the issues the demand
        // calls waiting are the ones the poll starts.
        if e.get("agree") == Some(&json!(true)) {
            let waiting = demand.as_ref().and_then(|v| v["waiting"].as_u64());
            if waiting != Some(d.picked.len() as u64) {
                bad.push(format!(
                    "the demand waits for {waiting:?}, the poll starts {:?}",
                    d.picked
                ));
            }
        }
        // starts: each issue of the record as "<n> start" or "<n> <code>";
        // edges: the record's edges whole; holds: "<n> <code>".
        let record = json!(d.starts.written(""));
        let words = |k: &str, of: &dyn Fn(&Value) -> String| -> Value {
            json!(record[k]
                .as_array()
                .unwrap()
                .iter()
                .map(of)
                .collect::<Vec<_>>())
        };
        let code = |v: &Value| v["reason"]["code"].as_str().unwrap_or("start").to_string();
        // texts: the issue's reason, word for word.
        for (n, x) in e
            .get("texts")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            let got = record["issues"]
                .as_array()
                .unwrap()
                .iter()
                .find(|v| v["issue"].as_u64() == n.parse().ok())
                .map(|v| &v["reason"]["text"]);
            if got != Some(x) {
                bad.push(format!("the reason of #{n} is {got:?}, not {x}"));
            }
        }
        let got = [
            (
                "starts",
                words("issues", &|v| format!("{} {}", v["issue"], code(v))),
            ),
            ("edges", record["edges"].clone()),
            (
                "holds",
                words("holds", &|v| format!("{} {}", v["issue"], code(v))),
            ),
        ];
        for (k, v) in got {
            if let Some(x) = e.get(k) {
                if *x != v {
                    bad.push(format!("{k} {v} not {x}"));
                }
            }
        }
        let needs = e.get("needs").cloned().unwrap_or_else(|| json!([]));
        if needs != json!(d.needs) {
            bad.push(format!("needs {:?} not {needs}", d.needs));
        }
        if !bad.is_empty() {
            failures.push(format!(
                "{name}:\n  {}\n  log: {:?}\n  actions: {:?}",
                bad.join("\n  "),
                d.log,
                actions
            ));
        }
    }
    assert!(
        name != "refresh" || told > 0,
        "no case drops a refresh that is in the start order"
    );
    assert!(
        failures.is_empty(),
        "{name}: {} failed\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn epic_label() {
    run_suite("epic_label");
}

#[test]
fn refine() {
    run_suite("refine");
}

#[test]
fn plan_start() {
    run_suite("plan_start");
}

#[test]
fn plan_store() {
    run_suite("plan_store");
}

#[test]
fn turns() {
    run_suite("turns");
}

#[test]
fn plan() {
    run_suite("plan");
}

#[test]
fn plan_answer() {
    run_suite("plan_answer");
}

#[test]
fn lean() {
    run_suite("lean");
}

#[test]
fn approval() {
    run_suite("approval");
}

#[test]
fn epic() {
    run_suite("epic");
}

#[test]
fn finish() {
    run_suite("finish");
}

#[test]
fn sweep() {
    run_suite("sweep");
}

#[test]
fn known() {
    run_suite("known");
}

/// The case of known.json named `name`, decided as a poll decides: each
/// issue a read of which failed during the decision is held and the rest
/// decided again. #7 and #8 are queued, and a read of #7 fails, which ends
/// one decision with the line the case expects: the poll holds #7, says
/// that line once as why, and #8 starts.
fn held_and_the_rest_decided(name: &str) {
    let path = format!("{}/tests/fixtures/known.json", env!("CARGO_MANIFEST_DIR"));
    let suite: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let c = suite["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["case"] == name)
        .expect("the case is in known.json");
    let why = c["expect"]["log"][0].as_str().unwrap();
    let why = why.strip_prefix("ERROR: ").unwrap_or(why).to_string();
    let (settings, snap) = world_of(&suite, c);
    let (s, settings) = (Snapshot::parse(&snap), Settings::parse(&settings));
    let credited = credits(&c.to_string(), &snap.to_string(), &settings);
    let mut held = Vec::new();
    let d = tehas_dispatch::decide_held(&s, &settings, &credited, false, &mut held);
    assert_eq!(d.exit, 0, "{:?}", d.log);
    assert_eq!(d.picked, vec![8]);
    assert_eq!(held.len(), 1);
    assert_eq!(held[0].issue, 7);
    let line = format!("skip #7: it could not be read this poll ({why}");
    let said: Vec<&String> = d.log.iter().filter(|l| l.starts_with(&line)).collect();
    assert_eq!(said.len(), 1, "{:?}", d.log);
}

/// #7 is under the blocked label, and its comments could not be read.
#[test]
fn an_issue_whose_comments_could_not_be_read_is_held_and_the_poll_decides_the_rest() {
    held_and_the_rest_decided(
        "an issue whose comments could not be read is held and the poll decides the rest",
    );
}

/// The label events of #7 could not be read.
#[test]
fn an_issue_whose_label_events_could_not_be_read_is_held_and_the_poll_decides_the_rest() {
    held_and_the_rest_decided(
        "an issue whose label events could not be read is held and the poll decides the rest",
    );
}

/// The body edit history of #7, edited after alice's label, could not be
/// read, and the question named #7 alone.
#[test]
fn an_issue_whose_edit_history_could_not_be_read_is_held_and_the_poll_decides_the_rest() {
    held_and_the_rest_decided(
        "an issue whose edit history could not be read is held and the poll decides the rest",
    );
}

/// The edit record of #7 was not read.
#[test]
fn an_issue_whose_edit_record_was_not_read_is_held_and_the_poll_decides_the_rest() {
    held_and_the_rest_decided(
        "an issue whose edit record was not read is held and the poll decides the rest",
    );
}

/// The same for a sub-issue of an approved epic, on the millwright's label.
#[test]
fn a_sub_issue_whose_edit_history_could_not_be_read_is_held_and_the_poll_decides_the_rest() {
    held_and_the_rest_decided(
        "a sub-issue whose edit history could not be read is held and the poll decides the rest",
    );
}

#[test]
fn refresh() {
    run_suite("refresh");
}

#[test]
fn start() {
    run_suite("start");
}

#[test]
fn starts() {
    run_suite("starts");
}

#[test]
fn guard() {
    run_suite("guard");
}

#[test]
fn images() {
    run_suite("images");
}

#[test]
fn read_only() {
    run_suite("read_only");
}

#[test]
fn millwright() {
    run_suite("fixer");
}

#[test]
fn park() {
    run_suite("park");
}

#[test]
fn limit() {
    run_suite("limit");
}

#[test]
fn red() {
    run_suite("red");
}

#[test]
fn room() {
    run_suite("room");
}

#[test]
fn demand() {
    run_suite("demand");
}

#[test]
fn queue() {
    run_suite("queue");
}

#[test]
fn slots() {
    run_suite("slots");
}

#[test]
fn host_start() {
    run_suite("host_start");
}

/// The loader's own cases.
#[test]
fn text_loader() {
    run_suite("text_loader");
}

#[test]
fn text_start() {
    run_suite("text_start");
}

#[test]
fn text_approved() {
    run_suite("text_approved");
}

#[test]
fn text_rules() {
    run_suite("text_rules");
}

#[test]
fn text_park() {
    run_suite("text_park");
}

#[test]
fn text_plan() {
    run_suite("text_plan");
}

#[test]
fn text_waits() {
    run_suite("text_waits");
}

#[test]
fn text_first() {
    run_suite("text_first");
}

#[test]
fn text_kept() {
    run_suite("text_kept");
}

/// The one hold a poll with no room must not read: the answer of the image
/// and the model costs a call, so the poll asks it only for a start.
const ASKED_FOR_A_START: &str = "its text links an attachment and TEHAS_WORK_IMAGES is 1";

/// The words for a hold whose line the start path left out, as one a poll
/// said already.
const NOT_LOGGED: &str = "the poll held it; the dispatch log says why";

/// The law of #5714 over every case of every suite: what a poll with no room
/// for a cycle says of an issue in the order is what the same poll with room
/// for all of them says, word for word, and `held` stands only on an issue
/// that poll starts. It acts on nothing and asks for no read of its own.
#[test]
fn a_poll_with_no_room_gives_each_issue_the_reason_a_poll_with_room_gives() {
    use tehas_core::starts::code;
    let dir = format!("{}/tests/fixtures", env!("CARGO_MANIFEST_DIR"));
    let (mut judged, mut wrong) = (BTreeSet::new(), Vec::new());
    for e in fs::read_dir(&dir).unwrap().flatten() {
        if e.path().extension().and_then(|x| x.to_str()) != Some("json") {
            continue;
        }
        let suite: Value = serde_json::from_str(&fs::read_to_string(e.path()).unwrap()).unwrap();
        for c in suite["cases"].as_array().into_iter().flatten() {
            let (mut settings, mut snap) = world_of(&suite, c);
            settings["TEHAS_MAX_CYCLES"] = json!(50);
            settings["TEHAS_MAX_AWAITING"] = json!(500);
            // Every road to a start: the three lists of rule 6, a retry
            // answered, a retry owed and a refresh asked for.
            const ROADS: [&str; 6] = [
                "ready",
                "blocked",
                "host_starts",
                "asking",
                "owed",
                "refresh_requests",
            ];
            let mut issues: Vec<u64> = ROADS
                .iter()
                .flat_map(|k| snap[*k].as_array().cloned().unwrap_or_default())
                .filter_map(|i| {
                    let named = i.get("number").or(i.get("issue")).cloned();
                    named.or(Some(i).filter(Value::is_u64))
                })
                .filter_map(|n| n.as_u64().or_else(|| n.as_str()?.parse().ok()))
                .collect();
            issues.sort_unstable();
            issues.dedup();
            snap["order"] = json!({"state": "ok", "issues": issues, "only": false});
            let settings = Settings::parse(&settings);
            let credited = credits(&c.to_string(), &snap.to_string(), &settings);
            let mut poll = |limit: Value| {
                snap["limit"] = limit;
                decide(&Snapshot::parse(&snap), &settings, &credited, false)
            };
            let open = poll(json!({"state": "none"}));
            let shut = poll(json!({"state": "ok", "cycles": 0, "plan": true}));
            // A poll that ended early, waits for a read or is paused judged
            // nothing, and one short of room for another reason not all.
            let whole = |d: &tehas_dispatch::Decision| {
                d.exit == 0 && d.needs.is_empty() && !d.paused && d.unread.is_empty()
            };
            if !whole(&open) || !whole(&shut) {
                continue;
            }
            let hold = shut
                .report
                .as_ref()
                .map(|r| r.hold.clone())
                .unwrap_or_default();
            // What the demand counts as waiting never says it is not ready.
            let demand = shut.demand.as_ref().map(Value::from);
            let waiting = demand.and_then(|d| d["waiting"].as_u64()).unwrap_or(0);
            let ready = |r: &Option<tehas_core::starts::Reason>| {
                r.as_ref().is_none_or(|r| r.code != code::NOT_READY)
            };
            let asked = shut.starts.issues.iter().filter(|(_, r)| ready(r));
            if (asked.count() as u64) < waiting {
                wrong.push(format!(
                    "{}: {waiting} wait, and the record is {:?}",
                    c["case"], shut.starts.issues
                ));
            }
            for (n, with) in &open.starts.issues {
                let Some(without) = shut.starts.verdict(*n) else {
                    wrong.push(format!("{}: #{n} is not judged", c["case"]));
                    continue;
                };
                let want = match with {
                    Some(r) if ["held", "no-room"].contains(&r.code.as_str()) => continue,
                    Some(r) if r.text.starts_with(ASKED_FOR_A_START) => continue,
                    // A hold the poll did not log again: with no room it is named.
                    Some(r) if r.text == NOT_LOGGED => continue,
                    Some(r) => (r.code.clone(), r.text.clone()),
                    None => ("held".to_string(), hold.clone()),
                };
                judged.insert(want.0.clone());
                let got = without.map(|r| (r.code.clone(), r.text.clone()));
                if got.as_ref() != Some(&want) {
                    wrong.push(format!("{}: #{n} is {got:?}, not {want:?}", c["case"]));
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    // The law is only as good as the checks the cases reach.
    for code in [
        code::HELD,
        code::PLANNING,
        code::BLOCKED,
        code::BLOCKED_LINK,
        code::OPEN_PR,
        code::EPIC,
        code::TOO_LARGE,
        code::PARKED,
        code::TEXT_CHANGED,
        code::NOT_ALLOWED,
        code::LABEL_OFF,
        code::MILLWRIGHT,
        code::DRIVER,
        code::ATTACHMENT,
        code::NO_APPROVAL,
    ] {
        assert!(judged.contains(code), "no case reaches {code}: {judged:?}");
    }
}

/// An issue whose label events could not be read leaves the demand unknown, and
/// changes nothing of what a poll with no room says of a refresh: over every
/// case with a request, the poll still asks the image what decides one, and
/// asks nothing else. The answer changes the reasons alone: no line and no
/// action.
#[test]
fn an_unread_issue_leaves_the_reason_of_a_refresh_as_it_is() {
    const UNREAD: u64 = 990;
    let dir = format!("{}/tests/fixtures", env!("CARGO_MANIFEST_DIR"));
    let (mut codes, mut wrong) = (BTreeSet::new(), Vec::new());
    for e in fs::read_dir(&dir).unwrap().flatten() {
        if e.path().extension().and_then(|x| x.to_str()) != Some("json") {
            continue;
        }
        let suite: Value = serde_json::from_str(&fs::read_to_string(e.path()).unwrap()).unwrap();
        for c in suite["cases"].as_array().into_iter().flatten() {
            let (settings, mut snap) = world_of(&suite, c);
            let requests = snap["refresh_requests"].clone();
            let (Some(asked), Some(answer)) = (requests.as_array(), snap.get("continues").cloned())
            else {
                continue;
            };
            let asked: Vec<u64> = asked.iter().filter_map(Value::as_u64).collect();
            if asked.is_empty() {
                continue;
            }
            snap["order"] = json!({"state": "ok", "issues": asked, "only": false});
            snap["limit"] = json!({"state": "ok", "cycles": 0, "plan": true});
            let settings = Settings::parse(&settings);
            let poll = |snap: &Value| {
                let credited = credits(&c.to_string(), &snap.to_string(), &settings);
                decide(&Snapshot::parse(snap), &settings, &credited, false)
            };
            let read = poll(&snap);
            if read.exit != 0 || read.paused || !read.needs.is_empty() || !read.unread.is_empty() {
                continue;
            }
            let ready = snap["ready"].as_array_mut().unwrap();
            ready.push(json!({"number": UNREAD, "labels": [{"name": GRANTING[0]}]}));
            snap["issues"][UNREAD.to_string()] = json!({"events": "not a list of events"});
            snap.as_object_mut().unwrap().remove("continues");
            let first = poll(&snap);
            assert_eq!(first.demand.as_ref().map(Value::from), Some(Value::Null));
            // As the poll does: what a decision needs is read, and it decides
            // again.
            if first.needs.contains(&"continues") {
                snap["continues"] = answer;
            }
            let last = poll(&snap);
            let done = |d: &tehas_dispatch::Decision| {
                let actions: Vec<Value> = d.actions.iter().map(Value::from).collect();
                (d.exit, d.picked.clone(), d.log.clone(), actions)
            };
            if first.needs != ["continues"] || !last.needs.is_empty() || done(&first) != done(&last)
            {
                wrong.push(format!(
                    "{}: needs {:?}, then {:?}; {:?}, then {:?}",
                    c["case"],
                    first.needs,
                    last.needs,
                    done(&first),
                    done(&last)
                ));
            }
            for n in asked {
                let of = |d: &tehas_dispatch::Decision| {
                    let why = d.starts.verdict(n).expect("the order names it");
                    why.map(|r| (r.code.clone(), r.text.clone()))
                };
                let (want, got) = (of(&read), of(&last));
                codes.extend(want.iter().map(|(code, _)| code.clone()));
                if got != want {
                    wrong.push(format!("{}: #{n} is {got:?}, not {want:?}", c["case"]));
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    // The law is only as good as the reasons the cases reach.
    assert!(
        codes.contains(tehas_core::starts::code::HELD) && codes.len() > 1,
        "{codes:?}"
    );
}

/// Every hold a fixture expects the poll to log has a code of its own, so a
/// rule whose words change does not fall to `other` unseen. A line listed
/// here has no code yet on purpose.
#[test]
fn every_logged_hold_of_the_fixtures_has_a_code() {
    const WITHOUT: &[&str] = &[
        // The label's own hold: its line says what it is, and no code does.
        "it carries tehas:refine",
        // Rule 5, the answers of a planning session: a turn, not a start.
        "the millwright's answer runs no turn",
        "the millwright saved the question after another account did",
        "the question answered is not the one this session is waiting on",
        "the ticked box matches no option on record",
        // Rule 2's clean-up of the running mark, not a hold of a start.
        "tehas:running is gone from it since the list was read",
        "marked tehas:running, and no cycle holds its lock",
    ];
    let dir = format!("{}/tests/fixtures", env!("CARGO_MANIFEST_DIR"));
    let mut other = Vec::new();
    for e in fs::read_dir(&dir).unwrap().flatten() {
        // The directory also holds the stub programs the harness loads,
        // which are bash, not suites.
        if e.path().extension().and_then(|x| x.to_str()) != Some("json") {
            continue;
        }
        let suite: Value = serde_json::from_str(&fs::read_to_string(e.path()).unwrap()).unwrap();
        for c in suite["cases"].as_array().into_iter().flatten() {
            for line in expected(&c["expect"]) {
                let Some(n) = line
                    .split_once('#')
                    .and_then(|(_, r)| r.split_once(':'))
                    .and_then(|(n, _)| n.parse::<u64>().ok())
                else {
                    continue;
                };
                let Some(text) = tehas_dispatch::starts::of_issue(&line, n) else {
                    continue;
                };
                if tehas_dispatch::starts::code_of(text) == tehas_core::starts::code::OTHER
                    && !WITHOUT.iter().any(|w| text.contains(w))
                {
                    other.push(line);
                }
            }
        }
    }
    other.sort();
    other.dedup();
    assert!(
        other.is_empty(),
        "lines with no code:\n{}",
        other.join("\n")
    );
}

/// #7 is owed a retry after a provider outage, and its body edit history
/// could not be read.
#[test]
fn an_owed_outage_retry_with_an_unreadable_edit_history_is_held_and_the_poll_decides_the_rest() {
    held_and_the_rest_decided(
        "an issue owed a retry after a provider outage whose edit history could not be read is held and the poll decides the rest",
    );
}

/// #7 is labelled to plan by alice, and its body edit history could not be
/// read.
#[test]
fn an_issue_to_plan_with_an_unreadable_edit_history_is_held_and_the_poll_decides_the_rest() {
    held_and_the_rest_decided(
        "an issue labelled to plan whose edit history could not be read is held and the poll decides the rest",
    );
}

/// Every case of every suite whose decision begins a planning turn is decided
/// again with the locks of its issues held and #88 ready: no turn begins, the
/// one that waits is said, and #88 starts as it does with no issue to plan.
/// The one place that begins a turn is counted too, so a new road goes by it.
#[test]
fn a_turn_that_waits_never_ends_the_decision_of_any_fixture() {
    let dir = format!("{}/tests/fixtures", env!("CARGO_MANIFEST_DIR"));
    let (mut first, mut next) = (0, 0);
    let mut bad = Vec::new();
    for file in fs::read_dir(dir).unwrap().flatten().map(|e| e.path()) {
        if file.extension().is_none_or(|x| x != "json") {
            continue;
        }
        let suite: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        for c in suite["cases"].as_array().unwrap() {
            let (settings, mut snap) = world_of(&suite, c);
            let settings = Settings::parse(&settings);
            let decided = |snap: &Value| {
                let credited = credits(&c.to_string(), &snap.to_string(), &settings);
                let d = decide(&Snapshot::parse(snap), &settings, &credited, false);
                let turn = d
                    .actions
                    .iter()
                    .map(Value::from)
                    .find(|a| a.get("plan_turn").is_some());
                (d, turn)
            };
            let Some(turn) = decided(&snap).1 else {
                continue;
            };
            let n = &turn["plan_turn"];
            snap["ready"] = json!([{"number": 88, "labels": [{"name": GRANTING[0]}]}]);
            snap["issues"]["88"] = json!({"events": [ready_event("alice", None)],
                "edit": {"lastEditedAt": null, "editor": null, "body": SPEC_BODY, "rawBody": SPEC_BODY},
                "work": {"number": 88, "state": "open", "body": "", "rawBody": "", "attachments": []},
                "prs": [], "comments": {"failed": true}, "park": null, "approval": null,
                "current": null, "refresh_said": ""});
            let mut none = snap.clone();
            let mut locks = Map::new();
            for (list, key) in [("plans", "number"), ("asking", "number")] {
                for x in snap[list].as_array().into_iter().flatten() {
                    locks.insert(x[key].to_string(), json!("T"));
                }
                none[list] = json!([]);
            }
            // A world that starts no cycle whatever is planned says nothing.
            if !decided(&none).0.picked.contains(&88) {
                continue;
            }
            snap["plan_locks"] = Value::Object(locks);
            let (d, begun) = decided(&snap);
            let line = format!("planning #{n} waits: a turn run by hand holds its lock since T");
            if begun.is_some() || !d.picked.contains(&88) || !d.log.contains(&line) {
                bad.push(format!("{} {}: {:?}", file.display(), c["case"], d.log));
            }
            match turn["kind"].as_str() {
                Some("next") => next += 1,
                _ => first += 1,
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    assert!(first > 0 && next > 0, "{first} first turns, {next} answers");
    let rules = include_str!("../src/decide/plan.rs").to_owned()
        + include_str!("../src/decide/retry.rs")
        + include_str!("../src/decide.rs");
    assert_eq!(rules.matches("Action::PlanTurn {").count(), 1);
}
