use super::*;
use crate::read::refusal::Source;
use crate::read::routes::Route;
use crate::read::world::{get, World, ERR};
use crate::tools::{self, Output};
use serde_json::{json, Value};
use tehas_core::read_access::line_of;
use tehas_core::read_folder::ReadFile;
use tehas_core::read_keys::Right;
use tehas_core::time::{iso, now};

/// An answer as a client reads it.
#[derive(Debug, PartialEq)]
struct Got {
    status: u16,
    head: String,
    body: String,
}

impl Got {
    fn of(answer: Answer) -> Got {
        let text = String::from_utf8(answer.bytes(1_800_000_000).0).unwrap();
        let (head, body) = text.split_once("\r\n\r\n").unwrap();
        assert!(head.contains(&format!("\r\nContent-Length: {}\r\n", body.len())));
        assert!(head.contains("\r\nDate: Fri, 15 Jan 2027 08:00:00 GMT\r\n"));
        assert!(head.contains("\r\nCache-Control: no-store\r\n"));
        Got {
            status: head[9..12].parse().unwrap(),
            head: head.to_string(),
            body: body.to_string(),
        }
    }

    fn is(why: Refusal) -> Got {
        let got = Got::of(why.into());
        assert!(got
            .head
            .contains("\r\nContent-Type: application/problem+json\r\n"));
        got
    }
}

fn ask(world: &World, head: &str) -> Got {
    Got::of(respond(&world.factory, head.as_bytes(), now(), |_| Ok(())).0)
}

/// An address that each route answers.
fn good(route: Route) -> String {
    let address = route.address().replace("{n}", "7").replace("{file}", "err");
    address.replace("{id}", "work-7-1792485967")
}

/// The specification's rights, written out: the server's own table is what is
/// tested here.
fn right_of(route: Route) -> Right {
    match route {
        Route::Status => Right::Status,
        Route::Issues => Right::Status,
        Route::Endings => Right::Status,
        Route::Events => Right::Events,
        Route::Decisions => Right::Events,
        Route::Runs => Right::Runs,
        Route::Run => Right::Runs,
        Route::Stop => Right::Runs,
        Route::Log => Right::Logs,
    }
}

// Harm: a key reads what it was not given, or its refusal tells a fact.
#[test]
fn each_route_opens_by_its_own_right_and_by_no_other() {
    let world = World::new("rights");
    for (n, right) in Right::ALL.into_iter().enumerate() {
        let one = world.key(n as u8, &[right]);
        let others: Vec<Right> = Right::ALL.into_iter().filter(|r| *r != right).collect();
        let others = world.key(n as u8 + 10, &others);
        for route in Route::ALL {
            let own = right_of(route);
            let refused = Got::is(Refusal::NoRight(own));
            let (by_one, by_others) = (
                ask(&world, &get(&good(route), &one)),
                ask(&world, &get(&good(route), &others)),
            );
            let (opens, shut) = if own == right {
                (by_one, by_others)
            } else {
                (by_others, by_one)
            };
            assert_eq!(opens.status, 200, "{route:?} {right:?} {opens:?}");
            assert_eq!(shut, refused, "{route:?} {right:?}");
        }
    }
}

// Harm: a reader starts a cycle on counts that nobody knows the age of, or
// takes a factory with a running cycle for an idle one.
#[test]
fn a_status_says_what_it_could_not_read() {
    let world = World::new("status");
    let key = world.key(1, &[Right::Status]);
    let live = |file: &str| world.factory.dirs.live.join(file);
    let t = iso(now());
    let status = |queue: &Value, at: Option<&str>| {
        let health = json!({"status": "pass", "time": t, "output": "Idle.",
            "checks": {"limit": {"state": "none"}, "cycles": [], "queue": queue}});
        std::fs::write(live("health.json"), health.to_string()).unwrap();
        let mut status = json!({"repo": "acme/widget", "paused": false, "planning": 0});
        if let Some(at) = at {
            status["generatedAt"] = json!(at);
        }
        std::fs::write(live("status.json"), status.to_string()).unwrap();
        let got = ask(&world, &get("/v1/status", &key));
        assert_eq!(got.status, 200, "{got:?}");
        serde_json::from_str::<Value>(&got.body).unwrap()
    };
    let bare = json!({"inLine": 0, "building": 0, "review": 0, "stopped": 0});
    let mut timed = bare.clone();
    timed["time"] = json!(t);
    for (queue, at, is_stale) in [
        (&timed, Some(&*t), false),
        (&Value::Null, Some(&*t), true),
        (&bare, Some(&*t), true),
        (&timed, None, true),
        (&Value::Null, None, true),
    ] {
        assert_eq!(status(queue, at)["stale"], is_stale, "{queue} {at:?}");
    }
    // Only the health run knows whether its empty list is none.
    std::fs::remove_file(live("running.json")).unwrap();
    assert_eq!(status(&timed, Some(&t))["cycles"], json!([]));
}

// Harm: a field that the health run could not read is answered with what
// stands there for it. A look of the server's own finds the file whole again.
#[test]
fn a_field_that_the_health_run_did_not_read_is_left_out() {
    let world = World::new("unread");
    let key = world.key(1, &[Right::Status]);
    let live = |file: &str| world.factory.dirs.live.join(file);
    let t = iso(now());
    let mut health: Value =
        serde_json::from_str(&std::fs::read_to_string(live("health.json")).unwrap()).unwrap();
    health["time"] = json!(t);
    health["checks"]["queue"]["time"] = json!(t);
    let mut status: Value =
        serde_json::from_str(&std::fs::read_to_string(live("status.json")).unwrap()).unwrap();
    status["generatedAt"] = json!(t);
    std::fs::write(live("status.json"), status.to_string()).unwrap();
    let mut poll: Value =
        serde_json::from_str(&std::fs::read_to_string(live("dispatch.json")).unwrap()).unwrap();
    poll["time"] = json!(t);
    let is_polled = |poll: &str| std::fs::write(live("dispatch.json"), poll).unwrap();
    is_polled(&poll.to_string());
    let answer = |names: Option<Value>| {
        let mut health = health.clone();
        if let Some(names) = names {
            health["checks"]["unknown"] = names;
        }
        std::fs::write(live("health.json"), health.to_string()).unwrap();
        ask(&world, &get("/v1/status", &key))
    };
    let fields = |names: Option<Value>| {
        let got = answer(names);
        assert_eq!(got.status, 200, "{got:?}");
        serde_json::from_str::<Value>(&got.body).unwrap()
    };
    let whole = fields(None);
    assert_eq!(whole["stale"], false);
    let without = |names: &[&str]| {
        let mut want = whole.clone();
        want["stale"] = json!(true);
        for name in names {
            assert!(want.as_object_mut().unwrap().remove(*name).is_some());
        }
        want
    };
    let named = [
        "output", "queue", "cycles", "demand", "harness", "manager", "hold", "held",
    ];
    for name in named {
        assert_eq!(fields(Some(json!([name]))), without(&[name]));
    }
    assert_eq!(fields(Some(json!(named))), without(&named));
    assert_eq!(fields(Some(json!([]))), whole);
    for names in [json!(null), json!("cycles"), json!([1]), json!(["cycle"])] {
        let refused = Got::is(Refusal::NoSource(Source::Live));
        assert_eq!(answer(Some(names.clone())), refused, "{names}");
    }
    // The server itself reads the poll's report.
    for text in ["", "{\"why\":", "5", "[]", "{}"] {
        is_polled(text);
        assert_eq!(fields(None), without(&["hold", "held"]), "{text}");
    }
    for (key, value, gone) in [
        ("why", json!("a-new-word"), "hold"),
        ("why", json!(null), "hold"),
        ("hold", json!(""), "hold"),
        ("held", json!(null), "held"),
        ("held", json!([poll["held"][0], {"issue": 22}]), "held"),
    ] {
        let mut poll = poll.clone();
        poll[key] = value;
        is_polled(&poll.to_string());
        assert_eq!(fields(None), without(&[gone]), "{poll}");
    }
    // Read, and nothing holds.
    let mut free = poll.clone();
    free["why"] = json!("");
    free["hold"] = json!("");
    free.as_object_mut().unwrap().remove("held");
    let mut old = poll.clone();
    old["time"] = json!(iso(now() - 3600));
    let mut nothing = without(&["hold", "held"]);
    nothing["stale"] = json!(false);
    for poll in [free, old] {
        is_polled(&poll.to_string());
        assert_eq!(fields(None), nothing, "{poll}");
    }
    std::fs::remove_file(live("dispatch.json")).unwrap();
    assert_eq!(fields(None), nothing);
}

// Harm: a client is built on a sample that the server never sends.
#[test]
fn a_status_with_a_part_left_out_is_its_sample() {
    let world = World::new("samples");
    let key = world.key(1, &[Right::Status]);
    let live = |file: &str| world.factory.dirs.live.join(file);
    let read = |text: &str| serde_json::from_str::<Value>(text).unwrap();
    let whole = read(include_str!("../../../../../api/read-status.empty.json"));
    let put = |file: &str, v: Value| std::fs::write(live(file), v.to_string()).unwrap();
    put("status.json", whole.clone());
    // What the health run says of itself is held in console/tests/read_status.rs.
    let health = |said: &Value, unread: &str, queue: &Value| {
        let mut health = whole.clone();
        health["status"] = said["status"].clone();
        health["output"] = said["output"].clone();
        health["checks"] = json!({"limit": whole["limit"], "cycles": [], "queue": queue,
            "unknown": [unread]});
        put("health.json", health);
        let got = ask(&world, &get("/v1/status", &key));
        assert_eq!(got.status, 200, "{got:?}");
        read(&got.body)
    };
    std::fs::remove_file(live("dispatch.json")).unwrap();
    let no_cycles = read(include_str!(
        "../../../../../api/read-status.no-cycles.json"
    ));
    assert_eq!(health(&no_cycles, "cycles", &whole["queue"]), no_cycles);
    let no_queue = read(include_str!("../../../../../api/read-status.no-queue.json"));
    assert_eq!(health(&no_queue, "queue", &Value::Null), no_queue);
}

// Harm: the two doors tell a reader two things of one factory.
#[test]
fn each_route_gives_the_facts_of_its_tool() {
    let world = World::new("facts");
    let key = world.key(1, &Right::ALL);
    let same = |address: &str, tool: &str, args: Value| {
        let got = ask(&world, &get(address, &key));
        let Output::Json(want) = tools::call(&world.factory.dirs, tool, &args.into()).unwrap()
        else {
            panic!("{tool} gave a file");
        };
        assert_eq!(got.status, 200, "{address}: {got:?}");
        assert!(got.head.contains("\r\nContent-Type: application/json\r\n"));
        assert_eq!(
            serde_json::from_str::<Value>(&got.body).unwrap(),
            want,
            "{address}"
        );
        want
    };
    same("/v1/status", "factory_status", json!({}));
    same("/v1/endings", "factory_endings", json!({}));
    same("/v1/issues", "factory_issues", json!({}));
    same("/v1/issues?", "factory_issues", json!({}));
    let queued = same(
        "/v1/issues?stage=queued",
        "factory_issues",
        json!({"stage": "queued"}),
    );
    assert!(queued.get("running").is_none(), "{queued}");
    same("/v1/decisions", "factory_decisions", json!({}));
    let two = same(
        "/v1/decisions?limit=2",
        "factory_decisions",
        json!({"limit": 2}),
    );
    assert_eq!(two["decisions"].as_array().unwrap().len(), 2);
    same("/v1/events", "factory_events", json!({}));
    let three = same("/v1/events?limit=3", "factory_events", json!({"limit": 3}));
    let next = three["next"].as_str().unwrap();
    let after = json!({"after": next, "limit": 5});
    let sent = format!("/v1/events?limit=5&after={next}");
    same(&sent, "factory_events", after.clone());
    // %2E is a dot.
    same(&sent.replace('.', "%2E"), "factory_events", after);
    let stop = same("/v1/issues/7/stop", "factory_park", json!({"issue": 7}));
    assert_eq!(stop["step"], "develop");
    // A log's folder that is away is not the runs' failure.
    std::fs::remove_dir_all(&world.factory.dirs.logs).unwrap();
    same("/v1/issues/7/stop", "factory_park", json!({"issue": 7}));
}

// Harm: a reader of the older name of a field finds it gone, or is told another
// thing by it than a reader of the newer one.
#[test]
fn a_stop_says_an_outage_under_both_its_names_and_always_alike() {
    let world = World::new("both-names");
    let key = world.key(1, &[Right::Runs]);
    for outage in [Some(true), Some(false), None] {
        let mut run = json!({"id": "work-7-1792485967", "kind": "work", "issue": 7,
            "started": iso(now() - 600), "outcome": "parked", "lastStep": "develop", "logs": []});
        if let Some(outage) = outage {
            run["providerOutage"] = json!(outage);
        }
        world.put_runs(30, &iso(now()), &[run]);
        let got = ask(&world, &get("/v1/issues/7/stop", &key));
        let mut ours: Value = serde_json::from_str(&got.body).unwrap();
        let args = json!({"issue": 7});
        let Output::Json(theirs) =
            tools::call(&world.factory.dirs, "factory_park", &args.into()).unwrap()
        else {
            panic!("factory_park gave a file");
        };
        let newer = ours.as_object_mut().unwrap().remove("providerOutage");
        assert_eq!(newer.as_ref(), ours.get("provider"), "{outage:?}: {ours}");
        assert_eq!(newer, outage.map(Value::from), "{ours}");
        // All else is the tool's, which has the older name alone.
        assert_eq!(ours, theirs, "{outage:?}");
    }
}

// Harm: the two doors tell a reader two things of one factory, or a filter
// that was taken is not used, and other runs look like the ones asked for.
#[test]
fn the_runs_are_those_of_the_tools_by_every_filter_and_page() {
    let world = World::new("runs");
    let key = world.key(1, &[Right::Runs]);
    let image = |n: u8| format!("sha256:{}", format!("{n:02x}").repeat(32));
    let run = |issue: i64, more: Value| {
        let mut run = json!({"id": format!("work-{issue}-1792485967"), "kind": "work",
            "issue": issue, "started": iso(now() - issue * 60), "outcome": "merged",
            "how": "approved", "failureKind": "model", "tehasVersion": "v2.4.0",
            "rukasVersion": "v3.0.0", "image": image(1),
            "logs": [{"word": "err", "name": "work-1.err", "bytes": 9}]});
        run.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        run
    };
    let runs = [
        run(1, json!({})),
        run(2, json!({"id": "plan-2-1792485967", "kind": "plan"})),
        run(3, json!({"outcome": "failed"})),
        run(4, json!({"failureKind": "verify+2"})),
        run(5, json!({"how": "outage-retry"})),
        run(6, json!({"image": image(2)})),
        run(7, json!({"tehasVersion": "v2.3.1"})),
        run(
            8,
            json!({"rukasVersion": "v2.0.0", "rukasCommit": "abc1234"}),
        ),
    ];
    world.put_runs(30, &iso(now()), &runs);
    let same = |address: &str, tool: &str, args: Value, was: &str, is: &str| {
        let got = ask(&world, &get(address, &key));
        assert_eq!(got.status, 200, "{address}: {got:?}");
        let got: Value = serde_json::from_str(&got.body).unwrap();
        let Output::Json(mut want) = tools::call(&world.factory.dirs, tool, &args.into()).unwrap()
        else {
            panic!("{tool} gave a file");
        };
        let facts = want.as_object_mut().unwrap().remove(was).unwrap();
        want[is] = facts;
        assert_eq!(got, want, "{address}");
        got
    };
    let list = |query: &str, args: Value| {
        let address = format!("/v1/runs{query}");
        let got = same(&address, "factory_sessions", args, "sessions", "runs");
        let next = got.get("next").map(|n| n.as_str().unwrap().to_string());
        let issues: Vec<i64> = got["runs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|run| run["issue"].as_i64().unwrap())
            .collect();
        (issues, next)
    };
    assert_eq!(list("", json!({})), ((1..=8).collect(), None));
    let hex = &image(2)[7..];
    for (query, args, issue) in [
        ("?issue=3", json!({"issue": 3}), 3),
        ("?kind=plan", json!({"kind": "plan"}), 2),
        ("?outcome=failed", json!({"outcome": "failed"}), 3),
        // A + stays one, and %2B is one.
        (
            "?failureKind=verify+2",
            json!({"failureKind": "verify+2"}),
            4,
        ),
        (
            "?failureKind=verify%2B2",
            json!({"failureKind": "verify+2"}),
            4,
        ),
        ("?how=outage-retry", json!({"how": "outage-retry"}), 5),
        (
            &format!("?image=sha256:{hex}"),
            json!({"image": image(2)}),
            6,
        ),
        (
            &format!("?image={}", &hex[..12]),
            json!({"image": hex[..12]}),
            6,
        ),
        ("?tehasVersion=v2.3.1", json!({"tehasVersion": "v2.3.1"}), 7),
        ("?rukasVersion=v2.0.0", json!({"rukasVersion": "v2.0.0"}), 8),
        (
            "?rukasVersion=abc1234&kind=work",
            json!({"rukasVersion": "abc1234", "kind": "work"}),
            8,
        ),
    ] {
        assert_eq!(list(query, args), (vec![issue], None), "{query}");
    }
    let (mut all, mut before) = (Vec::new(), None);
    for _ in 0..3 {
        let (query, args) = match &before {
            None => ("?limit=3".to_string(), json!({"limit": 3})),
            Some(id) => (
                format!("?limit=3&before={id}"),
                json!({"limit": 3, "before": id}),
            ),
        };
        let (issues, next) = list(&query, args);
        all.extend(issues);
        before = next;
    }
    assert_eq!((all, before), ((1..=8).collect(), None));
    for id in ["work-1-1792485967", "plan-2-1792485967"] {
        let address = format!("/v1/runs/{id}");
        let got = same(
            &address,
            "factory_session",
            json!({"id": id}),
            "session",
            "run",
        );
        assert_eq!(got["run"]["id"], id);
        assert_eq!(got["run"]["logs"], json!([]));
    }
}

// Harm: a reader takes a page from the start for the next one, or waits for a
// run that is not kept.
#[test]
fn a_run_that_is_not_kept_is_an_old_marker_or_no_run_with_the_days() {
    let world = World::new("kept");
    let key = world.key(1, &[Right::Runs]);
    let run = |id: &str, ago: i64| {
        json!({"id": id, "kind": "work", "issue": 7,
            "started": iso(now() - ago)})
    };
    let (old, kept) = ("work-7-1791000000", "work-7-1792485967");
    let runs = [run(kept, 600), run(old, 8 * 86_400)];
    world.put_runs(7, &iso(now()), &runs);
    assert_eq!(
        ask(&world, &get(&format!("/v1/runs/{kept}"), &key)).status,
        200
    );
    // One that has left the days, one that never was, and the cycle that runs.
    let running: Value = serde_json::from_str(
        &std::fs::read_to_string(world.factory.dirs.live.join("running.json")).unwrap(),
    )
    .unwrap();
    let cycle = format!("work-7-{}", running["cycles"][0]["startedAt"]);
    for id in [old, "work-9-1792485967", &cycle] {
        let one = ask(&world, &get(&format!("/v1/runs/{id}"), &key));
        assert_eq!(one, Got::is(Refusal::NoRun { days: 7 }), "{id}");
        let page = ask(&world, &get(&format!("/v1/runs?before={id}"), &key));
        assert_eq!(page, Got::is(Refusal::OldMarker { days: 7 }), "{id}");
    }
}

// Harm: a reader takes a run that lacks what it decides on, or a word that the
// document has not. Or one odd run hides all the others.
#[test]
fn a_run_that_misfits_is_left_out_of_the_list_and_alone_it_is_no_source() {
    let world = World::new("misfits");
    let key = world.key(1, &[Right::Runs]);
    let id = "work-7-1792485967";
    let good = json!({"id": id, "kind": "work", "issue": 7, "started": iso(now() - 600)});
    let mut other = good.clone();
    other["id"] = json!("work-8-1792485967");
    let ask_both = |run: &Value| {
        world.put_runs(30, &iso(now()), &[run, &other]);
        let list = ask(&world, &get("/v1/runs", &key));
        assert_eq!(list.status, 200, "{run}: {list:?}");
        let list: Value = serde_json::from_str(&list.body).unwrap();
        (list, ask(&world, &get(&format!("/v1/runs/{id}"), &key)))
    };
    let (list, one) = ask_both(&good);
    assert_eq!(list["runs"].as_array().unwrap().len(), 2);
    assert_eq!((list.get("leftOut"), one.status), (None, 200));
    let none = || Got::is(Refusal::NoSource(Source::Runs));
    let mut without = good.clone();
    without.as_object_mut().unwrap().remove("issue");
    let mut untimed = good.clone();
    untimed["ended"] = json!("SECRET");
    for run in [&without, &untimed] {
        let (list, one) = ask_both(run);
        assert_eq!(one, none(), "{run}");
        let ids: Vec<&Value> = list["runs"].as_array().unwrap().iter().collect();
        assert_eq!((ids.len(), &ids[0]["id"]), (1, &other["id"]), "{run}");
        assert_eq!(list["leftOut"], 1, "{run}");
        // The tools let both through, as before.
        let of_tool =
            |tool: &str, args: Value| match tools::call(&world.factory.dirs, tool, &args.into())
                .unwrap()
            {
                Output::Json(v) => v,
                Output::Blob { .. } => panic!("{tool} gave a file"),
            };
        let list = of_tool("factory_sessions", json!({}));
        assert_eq!(list["sessions"].as_array().unwrap().len(), 2, "{run}");
        assert!(list.get("leftOut").is_none(), "{list}");
        assert_eq!(
            of_tool("factory_session", json!({"id": id}))["session"]["id"],
            id
        );
    }
    // The list says nothing of a run's logs.
    let mut log = good.clone();
    log["logs"] = json!([{"word": "SECRET", "name": "a", "bytes": 1}]);
    let (list, one) = ask_both(&log);
    assert_eq!((list["runs"].as_array().unwrap().len(), one), (2, none()));
    // Those that the tools leave out too: a word that is none, and no time to
    // tell by whether it is of these days.
    let mut odd = good.clone();
    odd["outcome"] = json!("SECRET");
    let mut never = good.clone();
    never.as_object_mut().unwrap().remove("started");
    let mut once = good.clone();
    once["started"] = json!("SECRET");
    for run in [&odd, &never, &once] {
        let (list, one) = ask_both(run);
        assert_eq!(list["runs"].as_array().unwrap().len(), 1, "{run}");
        assert_eq!((&list["leftOut"], one), (&json!(1), none()), "{run}");
    }
    // A line that is no run at all has no id to ask for.
    let (list, one) = ask_both(&json!(["SECRET"]));
    assert_eq!(list["leftOut"], 1);
    assert_eq!(one, Got::is(Refusal::NoRun { days: 30 }));
    // One of before these days is none of them.
    let mut old = good.clone();
    old["started"] = json!(iso(now() - 40 * 86_400));
    assert!(ask_both(&old).0.get("leftOut").is_none());
}

// Harm: one record without a time makes every run that stands behind it an
// error when it is asked for by its id.
#[test]
fn a_run_behind_a_record_without_a_time_is_found() {
    let world = World::new("behind");
    let key = world.key(1, &[Right::Runs]);
    let [bad, good] = ["work-7-1792485967", "work-8-1792485967"];
    let run = json!({"id": good, "kind": "work", "issue": 8, "started": iso(now() - 600)});
    let untimed = json!({"id": bad, "kind": "work", "issue": 7});
    world.put_runs(30, &iso(now()), &[&untimed, &run]);
    for (id, status) in [(bad, 503), (good, 200)] {
        let got = ask(&world, &get(&format!("/v1/runs/{id}"), &key));
        assert_eq!(got.status, status, "{id}: {got:?}");
        let args = json!({"id": id}).into();
        let of_tool = tools::call(&world.factory.dirs, "factory_session", &args);
        assert_eq!(of_tool.is_ok(), status == 200, "{id}");
    }
}

// Harm: a part of the runs, read before a fault, is taken for all there are: a
// run that is not in it for one that never was, a count that is too small.
#[test]
fn runs_whose_reading_broke_off_are_no_answer() {
    use crate::snapshot::opened;
    let world = World::new("cut");
    let key = world.key(1, &[Right::Runs]);
    let run = json!({"id": "work-7-1792485967", "kind": "work", "issue": 7,
        "started": iso(now() - 600), "outcome": "failed"});
    let fresh = || {
        let _ = std::fs::remove_dir(world.factory.dirs.sessions.join(crate::snapshot::FILE));
        world.put_runs(30, &iso(now()), &[&run]);
    };
    let of_tools = [
        ("factory_sessions", json!({})),
        ("factory_failures", json!({})),
        ("factory_issue", json!({"issue": 7})),
        ("factory_search", json!({"issue": 7, "text": "a word"})),
    ];
    let faults: [fn(&std::path::Path); 3] = [
        |_| {},
        |file| std::fs::remove_file(file).unwrap(),
        // A folder opens and cannot be read.
        |file| {
            std::fs::remove_file(file).unwrap();
            std::fs::create_dir(file).unwrap();
        },
    ];
    for (n, fault) in faults.into_iter().enumerate() {
        for (tool, args) in &of_tools {
            fresh();
            opened::watch(fault);
            let got = tools::call(&world.factory.dirs, tool, &args.clone().into());
            assert_eq!(got.is_ok(), n == 0, "{tool}, fault {n}");
        }
        fresh();
        let got = ask(&world, &get("/v1/runs", &key));
        opened::watch(|_| {});
        if n > 0 {
            assert_eq!(got, Got::is(Refusal::NoSource(Source::Runs)), "fault {n}");
        }
    }
}

// Harm: a run that is left out ends the list, shortens a page, or makes the
// next page begin at another place, and a run is lost or given twice.
#[test]
fn over_the_pages_each_run_that_fits_is_given_once() {
    let world = World::new("pages");
    let key = world.key(1, &[Right::Runs]);
    for fits in 0..1u32 << 7 {
        let runs: Vec<Value> = (0..7)
            .map(|n| {
                let mut run = json!({"id": format!("work-{}-1792485967", n + 1), "kind": "work",
                    "issue": n + 1, "started": iso(now() - 600 - n)});
                // One of three ways not to fit.
                if fits & 1 << n == 0 {
                    match n % 3 {
                        0 => drop(run.as_object_mut().unwrap().remove("issue")),
                        1 => drop(run.as_object_mut().unwrap().remove("started")),
                        _ => run = json!([n]),
                    }
                }
                run
            })
            .collect();
        world.put_runs(30, &iso(now()), &runs);
        let want: Vec<i64> = (1..=7).filter(|n| fits & 1 << (n - 1) != 0).collect();
        let (mut got, mut before) = (Vec::new(), String::new());
        let mut left_out = 0;
        loop {
            let page = ask(&world, &get(&format!("/v1/runs?limit=2{before}"), &key));
            assert_eq!(page.status, 200, "{fits:b} {page:?}");
            let page: Value = serde_json::from_str(&page.body).unwrap();
            left_out += page["leftOut"].as_u64().unwrap_or(0);
            let rows = page["runs"].as_array().unwrap();
            got.extend(rows.iter().map(|run| run["issue"].as_i64().unwrap()));
            let Some(next) = page.get("next") else {
                break;
            };
            assert_eq!((rows.len(), next), (2, &rows[1]["id"]), "{fits:b}");
            assert!(got.len() < want.len(), "{fits:b}: nothing comes after it");
            before = format!("&before={}", next.as_str().unwrap());
        }
        assert_eq!(got, want, "{fits:b}");
        // On one page every run that was left out is counted.
        let all = ask(&world, &get("/v1/runs", &key));
        let all: Value = serde_json::from_str(&all.body).unwrap();
        let left = 7 - want.len();
        assert_eq!(
            all["leftOut"].as_u64().unwrap_or(0),
            left as u64,
            "{fits:b}"
        );
        assert_eq!(left_out, left as u64, "{fits:b}: over the pages");
    }
}

// Harm: a file that is read for links alone, which this server does not give,
// hides the runs.
#[test]
fn the_runs_are_the_same_with_a_broken_status_and_with_none() {
    let world = World::new("no-status");
    let key = world.key(1, &[Right::Runs]);
    let file = world.factory.dirs.live.join("status.json");
    let both = || {
        [Route::Runs, Route::Run].map(|route| {
            let got = ask(&world, &get(&good(route), &key));
            assert_eq!(got.status, 200, "{route:?} {got:?}");
            got
        })
    };
    let whole = both();
    std::fs::write(&file, "{").unwrap();
    assert_eq!(both(), whole);
    // The tools give links, and say that they could not read them.
    for (tool, args) in [
        ("factory_sessions", json!({})),
        ("factory_session", json!({"id": "work-7-1792485967"})),
    ] {
        assert!(tools::call(&world.factory.dirs, tool, &args.into()).is_err());
    }
    std::fs::remove_file(&file).unwrap();
    assert_eq!(both(), whole);
}

// Harm: a stranger learns which routes there are, or a key what it may not
// read. One request has every fault, and loses them one by one.
#[test]
fn the_checks_run_in_their_order() {
    let world = World::new("order");
    let events = world.key(1, &[Right::Events]);
    let runs = world.key(2, &[Right::Runs]);
    let head = |method: &str, address: &str, key: &str, more: &str| {
        get(address, key).replacen("GET", method, 1) + more
    };
    let (body, page) = ("\r\nContent-Length: 1", "\r\nOrigin: https://example.com");
    let none = "tehasr_";
    let steps: [(String, bool, Refusal); 8] = [
        (
            head("PUT", "/v1/x", none, &(body.to_string() + page)),
            false,
            Refusal::BadRequest,
        ),
        (head("PUT", "/v1/x", none, page), false, Refusal::Browser),
        (head("PUT", "/v1/x", none, ""), false, Refusal::NoKey),
        (head("PUT", "/v1/x", &events, ""), false, Refusal::TooMany),
        (head("PUT", "/v1/x", &events, ""), true, Refusal::Method),
        (head("GET", "/v1/x", &events, ""), true, Refusal::NoRoute),
        (
            head("GET", "/v1/issues/x/stop?y", &events, ""),
            true,
            Refusal::NoRight(Right::Runs),
        ),
        (
            head("GET", "/v1/issues/x/stop?y", &runs, ""),
            true,
            Refusal::BadParameter("n"),
        ),
    ];
    for (head, has_room, want) in steps {
        let mut asked = 0;
        let (answer, place) = respond(&world.factory, head.as_bytes(), now(), |_| {
            asked += 1;
            if has_room {
                Ok(())
            } else {
                Err(Refusal::TooMany)
            }
        });
        // No place is asked for before the key is good.
        let is_known = has_room || want == Refusal::TooMany;
        assert_eq!(
            (asked, place.is_some()),
            (u32::from(is_known), has_room),
            "{want:?}"
        );
        assert_eq!(Got::of(answer), Got::is(want));
    }
}

// Harm: a filter that was misspelt, or given twice, looks like an answer to
// the question that was asked.
#[test]
fn a_parameter_that_the_route_does_not_know_or_take_is_refused_by_its_name() {
    let world = World::new("parameters");
    let key = world.key(1, &Right::ALL);
    for (address, name) in [
        ("/v1/status?limit=1", "unknown"),
        ("/v1/issues/7/stop?n=7", "unknown"),
        ("/v1/issues/7/stop?issue=7", "unknown"),
        ("/v1/issues?Stage=queued", "unknown"),
        ("/v1/issues?st%61ge=queued", "unknown"),
        ("/v1/issues?&", "unknown"),
        ("/v1/issues?stage=queued&", "unknown"),
        ("/v1/issues?=queued", "unknown"),
        ("/v1/issues?stage", "stage"),
        ("/v1/issues?stage=", "stage"),
        ("/v1/issues?stage=late", "stage"),
        ("/v1/issues?stage=queued+", "stage"),
        ("/v1/issues?stage=queued%", "stage"),
        ("/v1/issues?stage=queued%2", "stage"),
        ("/v1/issues?stage=queued%+f", "stage"),
        ("/v1/issues?stage=%ff", "stage"),
        // Taken out twice it would be "queued".
        ("/v1/issues?stage=%2571ueued", "stage"),
        ("/v1/issues?stage=queued&stage=queued", "stage"),
        ("/v1/events?limit=1&limit=1", "limit"),
        ("/v1/events?limit=0", "limit"),
        ("/v1/events?limit=501", "limit"),
        ("/v1/events?limit=+5", "limit"),
        ("/v1/events?limit=05", "limit"),
        ("/v1/events?limit=5.0", "limit"),
        ("/v1/events?limit=%35", "limit"),
        ("/v1/events?limit=", "limit"),
        ("/v1/events?limit=18446744073709551617", "limit"),
        ("/v1/events?after=", "after"),
        ("/v1/events?after=1.2", "after"),
        ("/v1/decisions?limit=201", "limit"),
        ("/v1/decisions?limit=-1", "limit"),
        ("/v1/issues/0/stop", "n"),
        ("/v1/issues/07/stop", "n"),
        ("/v1/issues/+7/stop", "n"),
        ("/v1/issues/%37/stop", "n"),
        ("/v1/issues/1000000000/stop", "n"),
        ("/v1/runs?days=7", "unknown"),
        ("/v1/runs?failurekind=model", "unknown"),
        ("/v1/runs?kind=work&kind=work", "kind"),
        ("/v1/runs?issue=0", "issue"),
        ("/v1/runs?issue=07", "issue"),
        ("/v1/runs?issue=1000000000", "issue"),
        ("/v1/runs?kind=", "kind"),
        ("/v1/runs?kind=dev", "kind"),
        ("/v1/runs?outcome=landed", "outcome"),
        ("/v1/runs?failureKind=a%20b", "failureKind"),
        ("/v1/runs?how=Refine", "how"),
        ("/v1/runs?image=0a1b2c3d4e5", "image"),
        ("/v1/runs?tehasVersion=", "tehasVersion"),
        ("/v1/runs?rukasVersion=v1/2", "rukasVersion"),
        ("/v1/runs?limit=0", "limit"),
        ("/v1/runs?limit=201", "limit"),
        ("/v1/runs?before=", "before"),
        ("/v1/runs?before=work-07-1792485967", "before"),
        ("/v1/runs/work-7-1792485967?limit=1", "unknown"),
        ("/v1/runs/work-7-1792485967?id=work-7-1792485967", "unknown"),
        ("/v1/runs/work-07-1792485967", "id"),
        ("/v1/runs/dev-7-1792485967", "id"),
        ("/v1/runs/work-7", "id"),
        ("/v1/runs/7", "id"),
        // Nothing of an address is decoded.
        ("/v1/runs/work%2D7-1792485967", "id"),
        ("/v1/runs/work-07-1792485967/logs/err", "id"),
        ("/v1/runs/../logs/err", "id"),
        ("/v1/runs/x/logs/x?y", "id"),
        ("/v1/runs/work-7-1792485967/logs/x?y", "file"),
        ("/v1/runs/work-7-1792485967/logs/..", "file"),
        ("/v1/runs/work-7-1792485967/logs/..%2Fkeys.json", "file"),
        ("/v1/runs/work-7-1792485967/logs/dispatch.log", "file"),
        ("/v1/runs/work-7-1792485967/logs/Err", "file"),
        ("/v1/runs/work-7-1792485967/logs/%65rr", "file"),
        ("/v1/runs/work-7-1792485967/logs/err?gzip=true", "unknown"),
        ("/v1/runs/work-7-1792485967/logs/err?issue=7", "unknown"),
        ("/v1/runs/work-7-1792485967/logs/err?file=err", "unknown"),
        ("/v1/runs/work-7-1792485967/logs/err?offset=-1", "offset"),
        ("/v1/runs/work-7-1792485967/logs/err?offset=00", "offset"),
        ("/v1/runs/work-7-1792485967/logs/err?offset=", "offset"),
        (
            "/v1/runs/work-7-1792485967/logs/err?offset=0&offset=0",
            "offset",
        ),
        ("/v1/runs/work-7-1792485967/logs/err?bytes=1048577", "bytes"),
        ("/v1/runs/work-7-1792485967/logs/err?bytes=1.5", "bytes"),
        // The address is read before what stands after the ?.
        ("/v1/runs/7?y", "id"),
        ("/v1/issues/0/stop?y", "n"),
    ] {
        let got = ask(&world, &get(address, &key));
        let body: Value = serde_json::from_str(&got.body).unwrap();
        assert_eq!(
            (got.status, &body["parameter"]),
            (400, &json!(name)),
            "{address}"
        );
        assert!(body["type"].as_str().unwrap().ends_with(":bad-parameter"));
    }
    for route in Route::ALL {
        let got = ask(&world, &get(&(good(route) + "?x=1"), &key));
        assert_eq!(got, Got::is(Refusal::BadParameter("unknown")), "{route:?}");
    }
}

#[test]
fn an_address_that_is_not_quite_a_route_is_none() {
    let world = World::new("addresses");
    let key = world.key(1, &Right::ALL);
    for address in [
        "/",
        "*",
        "/v1",
        "/v1/",
        "v1/status",
        "//v1/status",
        "/v1//status",
        "/v1/status/",
        "/v1/Status",
        "/v1/%73tatus",
        "/v1/../v1/status",
        "/v1/status#a",
        "/v2/status",
        "/v1/issues//stop",
        "/v1/issues/7",
        "/v1/issues/7/",
        "/v1/issues/7/stop/",
        "/v1/issues/7/8/stop",
        "/v1/issues/{n}/start",
        "https://tehas-read/v1/status",
        "/mcp",
        "/v1/runs/",
        "/v1/runs/work-7-1792485967/",
        "/v1/runs/work-7-1792485967/logs",
        "/v1/runs/work-7-1792485967/logs/",
        "/v1/runs/work-7-1792485967/logs/err/",
        "/v1/runs/work-7-1792485967/logs/../../../keys",
        "/v1/runs/work-7-1792485967/log/err",
        "/v1/runs//logs/err",
    ] {
        assert_eq!(
            ask(&world, &get(address, &key)),
            Got::is(Refusal::NoRoute),
            "{address}"
        );
    }
    for method in ["HEAD", "POST", "PUT", "DELETE", "OPTIONS", "get", "X-ANY"] {
        for route in Route::ALL {
            let head = get(&good(route), &key).replacen("GET", method, 1);
            assert_eq!(ask(&world, &head), Got::is(Refusal::Method), "{method}");
        }
    }
}

// Harm: a file that is away reads as a factory with nothing to do.
#[test]
fn a_file_that_is_missing_or_misfits_is_no_source_and_says_which() {
    let world = World::new("sources");
    let key = world.key(1, &Right::ALL);
    let live = |file: &str| world.factory.dirs.live.join(file);
    let is = |route: Route, source: Source| {
        let got = ask(&world, &get(&good(route), &key));
        assert_eq!(got, Got::is(Refusal::NoSource(source)), "{route:?}");
    };
    let fine = |route: Route| {
        let got = ask(&world, &get(&good(route), &key));
        assert_eq!(got.status, 200, "{route:?} {got:?}");
        serde_json::from_str::<Value>(&got.body).unwrap()
    };
    // Whole JSON that lacks what a reader decides on, or has it in another form.
    let was = std::fs::read_to_string(live("health.json")).unwrap();
    for (from, to) in [
        (r#""status":"pass","#, ""),
        (r#""time":"2026-01-01T00:00:00Z","#, ""),
        (r#""time":"2026-01-01T00:00:00Z""#, r#""time":"2026-01-01""#),
        (r#""limit":{"state":"none"},"#, r#""limit":{},"#),
        (
            r#""limit":{"state":"none"},"#,
            r#""limit":{"state":"SECRET"},"#,
        ),
    ] {
        assert!(was.contains(from), "{from}");
        std::fs::write(live("health.json"), was.replacen(from, to, 1)).unwrap();
        is(Route::Status, Source::Live);
    }
    std::fs::write(live("health.json"), &was).unwrap();
    fine(Route::Status);
    for file in ["status.json", "endings.json", "health.json"] {
        std::fs::remove_file(live(file)).unwrap();
    }
    for route in [Route::Status, Route::Issues, Route::Endings] {
        is(route, Source::Live);
    }
    let runs = world.factory.dirs.sessions.join(crate::snapshot::FILE);
    std::fs::write(&runs, "{}\n").unwrap();
    let of_runs = [Route::Runs, Route::Run, Route::Stop, Route::Log];
    for route in of_runs {
        is(route, Source::Runs);
    }
    std::fs::remove_file(&runs).unwrap();
    for route in of_runs {
        is(route, Source::Runs);
    }
    // A new factory has no log yet. One that does not read is something else,
    // and so is a folder of logs that is not there.
    let log = world.factory.dirs.logs.join("dispatch.log");
    std::fs::remove_file(&log).unwrap();
    assert_eq!(
        fine(Route::Decisions),
        json!({"api": 1, "decisions": [], "whole": true})
    );
    fine(Route::Events);
    std::fs::create_dir(&log).unwrap();
    is(Route::Decisions, Source::Logs);
    is(Route::Events, Source::Logs);
    std::fs::remove_dir_all(&world.factory.dirs.logs).unwrap();
    is(Route::Decisions, Source::Logs);
    is(Route::Events, Source::Logs);
    is(Route::Log, Source::Logs);
}

// Harm: a stranger learns which ids exist, or a removed key reads on.
#[test]
fn a_missing_a_wrong_and_a_removed_key_get_one_answer() {
    let world = World::new("keys");
    let (key, gone) = (world.key(1, &Right::ALL), world.key(2, &Right::ALL));
    let ended = world.key_until(3, &Right::ALL, 1_700_000_000);
    let status = |key: &str| ask(&world, &get("/v1/status", key));
    assert_eq!(status(&gone).status, 200);
    world.remove(2);
    let refused = Got::is(Refusal::NoKey);
    assert!(
        refused.head.contains("\r\nWWW-Authenticate: Bearer\r\n")
            || refused.head.ends_with("\r\nWWW-Authenticate: Bearer")
    );
    let mut wrong = key.clone();
    wrong.pop();
    wrong.push('_');
    for no_key in [gone.as_str(), &wrong, "", "x", &format!("{key} ")[1..]] {
        assert_eq!(status(no_key), refused);
    }
    let without = "GET /v1/status HTTP/1.1\r\nHost: x";
    assert_eq!(ask(&world, without), refused);
    let basic = get("/v1/status", &key).replace("Bearer", "Basic");
    assert_eq!(ask(&world, &basic), refused);
    let is_ended = Got::is(Refusal::KeyEnded {
        ended: 1_700_000_000,
    });
    assert_eq!(status(&ended), is_ended);
    assert!(is_ended.body.contains(r#""ended":"2023-11-14T22:13:20Z""#));
    // A list that does not read opens nothing, to nobody.
    std::fs::write(world.factory.keys.path(ReadFile::Keys), "{").unwrap();
    for any in [key.as_str(), &wrong] {
        assert_eq!(status(any), Got::is(Refusal::NoSource(Source::Keys)));
    }
}

// Harm: a key or a forged text that a client put in the wrong place comes
// back in an answer, from where it goes into the reader's log.
#[test]
fn nothing_that_a_client_sent_is_in_an_answer() {
    let world = World::new("echo");
    let key = world.key(1, &Right::ALL);
    let planted = format!("Zq{}", &key[7..]);
    let heads = [
        get(&format!("/v1/{planted}"), &key),
        get(&format!("/v1/issues/{planted}/stop"), &key),
        get(&format!("/v1/status?{planted}"), &key),
        get(&format!("/v1/status?{planted}={planted}"), &key),
        get(&format!("/v1/issues?stage={planted}"), &key),
        get(&format!("/v1/events?after={planted}"), &key),
        get(&format!("/v1/events?limit={planted}"), &key),
        get(&format!("/v1/runs/{planted}"), &key),
        get(&format!("/v1/runs/{planted}/logs/err"), &key),
        get(&(good(Route::Log).replace("err", &planted)), &key),
        get(&format!("{}?offset={planted}", good(Route::Log)), &key),
        get(&format!("{}?{planted}=1", good(Route::Log)), &key),
        get(&format!("/v1/runs?failureKind={planted}!"), &key),
        get(&format!("/v1/runs?failureKind={planted}"), &key),
        get(&format!("/v1/runs?before={planted}"), &key),
        get(&format!("/v1/runs?issue={planted}"), &key),
        get("/v1/status", &planted),
        get("/v1/status", &key).replacen("GET", &planted, 1),
        get("/v1/status", &key) + &format!("\r\nOrigin: {planted}"),
        get("/v1/status", &key) + &format!("\r\n{planted}: {planted}"),
        get("/v1/status", &key) + &format!("\r\n{planted}"),
        format!("{planted} {planted} {planted}\r\n{planted}"),
    ];
    for head in heads {
        let answer = respond(&world.factory, head.as_bytes(), now(), |_| Ok(())).0;
        // The access log has the id of a key that is proven, and nothing else.
        let mut seen = answer.seen.clone();
        assert!(seen.key.take().is_none_or(|id| id.text() == &key[7..15]));
        let logged = String::from_utf8(line_of(&seen)).unwrap();
        let got = Got::of(answer);
        let text = got.head + &got.body + &logged;
        for part in [&planted, &key, &key[7..15], &key[16..36], "Zq"] {
            assert!(!text.contains(part), "{} has a part of it", got.status);
        }
    }
}

// Harm: nobody can say later whose key read what, or a stranger's word on an id
// is taken for the key's.
#[test]
fn the_access_log_has_the_key_once_it_is_proven_and_the_run_once_it_is_found() {
    let world = World::new("seen");
    let ends = now() + 60;
    let good_key = world.key_until(1, &Right::ALL, ends);
    let status_key = world.key_until(2, &[Right::Status], ends);
    let log = good(Route::Log);
    let seen = |head: &str, at: i64| {
        let seen = respond(&world.factory, head.as_bytes(), at, |_| Ok(()))
            .0
            .seen;
        let run = seen
            .log
            .as_ref()
            .map(|(run, file)| (run.text(), file.word()));
        format!(
            "{} {} {} {run:?} {}",
            seen.key.as_ref().map_or("-", |key| key.text()),
            seen.status,
            seen.refused.map_or("-", Kind::word),
            seen.route.map_or("-", |route| route.word())
        )
    };
    let run = "Some((\"work-7-1792485967\", \"err\"))";
    let route = "read-log";
    let no_run = "/v1/runs/work-9-1792485967/logs/err";
    for (address, key, at, want) in [
        (
            "/v1/status",
            &good_key,
            0,
            "01010101 200 - None read-status".to_string(),
        ),
        ("/v1/x", &good_key, 0, "01010101 404 no-route None -".into()),
        (&log, &good_key, 0, format!("01010101 200 - {run} {route}")),
        (
            &(log.clone() + "?offset=9"),
            &good_key,
            0,
            format!("01010101 400 past-end {run} {route}"),
        ),
        (
            no_run,
            &good_key,
            0,
            format!("01010101 404 no-run None {route}"),
        ),
        (
            &log,
            &status_key,
            0,
            format!("02020202 403 no-right None {route}"),
        ),
        (
            "/v1/status",
            &good_key,
            60,
            "01010101 401 key-ended None -".into(),
        ),
        (
            "/v1/status",
            &good_key.replace("01010101", "02020202"),
            0,
            "- 401 no-key None -".into(),
        ),
    ] {
        assert_eq!(seen(&get(address, key), ends - 1 + at), want);
    }
    let bad = seen("GET /v1/status", ends - 1);
    assert_eq!(bad, "- 400 bad-request None -");
}

// Harm: a log is given and nobody wrote down who read it.
#[test]
fn a_log_that_is_not_written_down_is_not_given_and_the_other_routes_go_on() {
    let mut world = World::new("not-kept");
    let key = world.key(1, &Right::ALL);
    put_log(&world, b"a line\n");
    let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let is_kept = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (asks, keeps) = (asked.clone(), is_kept.clone());
    world.factory.access = AccessLog::of(move |key, run, file| {
        let line = [key.text(), run.text(), file.word()].join(" ");
        asks.lock().unwrap().push(line);
        keeps.load(std::sync::atomic::Ordering::SeqCst)
    });
    let log = get(&good(Route::Log), &key);
    let refused = Got::is(Refusal::NoSource(Source::ReadLog));
    assert_eq!(ask(&world, &log), refused);
    // Its size alone is a read of it too.
    let size = get(&(good(Route::Log) + "?bytes=0"), &key);
    assert_eq!(ask(&world, &size), refused);
    assert_eq!(world.factory.logs.counts(), (0, 0));
    for route in Route::ALL.into_iter().filter(|r| *r != Route::Log) {
        assert_eq!(ask(&world, &get(&good(route), &key)).status, 200);
    }
    is_kept.store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(ask(&world, &log).status, 200);
    // What is refused was not read.
    for address in [
        good(Route::Log) + "?offset=99",
        good(Route::Log).replace("work-7", "work-9"),
        good(Route::Log).replace("err", "console"),
    ] {
        assert_ne!(ask(&world, &get(&address, &key)).status, 200);
    }
    let line = "01010101 work-7-1792485967 err";
    assert_eq!(*asked.lock().unwrap(), [line; 3]);
}

#[test]
fn a_date_is_as_http_writes_it() {
    assert_eq!(date(0), "Thu, 01 Jan 1970 00:00:00 GMT");
    assert_eq!(date(1_792_567_680), "Wed, 21 Oct 2026 07:28:00 GMT");
}

/// A sample of api/, as a reader's tests have it.
fn sample(name: &str) -> Value {
    let api = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../api");
    let text = std::fs::read_to_string(api.join(format!("{name}.json"))).unwrap();
    serde_json::from_str(&text).unwrap()
}

// Harm: a reader is built on a sample that no factory answers.
#[test]
fn the_samples_of_a_factory_with_nothing_to_tell_are_its_answers() {
    let world = World::new("empty");
    let key = world.key(1, &Right::ALL);
    let dirs = &world.factory.dirs;
    let t = "2026-10-20T08:46:04Z";
    let checks = json!({"limit": {"state": "none"}, "cycles": [], "plans": [], "failed": [],
        "queue": {"time": t, "inLine": 0, "building": 0, "review": 0, "stopped": 0}});
    let health = json!({"status": "pass", "time": t, "output": "Idle.", "checks": checks});
    let status = json!({"generatedAt": t, "repo": "acme/widget", "paused": false, "planning": 0,
        "queued": [], "running": [], "awaiting": [], "stopped": [], "completed": []});
    let ends = json!([]);
    for file in std::fs::read_dir(&dirs.live).unwrap() {
        std::fs::remove_file(file.unwrap().path()).unwrap();
    }
    for (file, text) in [
        ("health.json", &health),
        ("status.json", &status),
        ("endings.json", &ends),
    ] {
        std::fs::write(dirs.live.join(file), text.to_string()).unwrap();
    }
    for log in ["dispatch.log", "refresh.log"] {
        std::fs::remove_file(dirs.logs.join(log)).unwrap();
    }
    let run = json!({"id": "work-7-1792485967", "kind": "work", "issue": 7,
        "started": "2026-10-20T08:46:07Z", "outcome": "refused"});
    let mut logged = run.clone();
    logged["logs"] = json!([{"word": "err", "name": ERR, "bytes": 0}]);
    for route in Route::ALL {
        // The one run that is kept is no plan.
        let none = if route == Route::Runs {
            "?kind=plan"
        } else {
            ""
        };
        let run = if route == Route::Log { &logged } else { &run };
        world.put_runs(36_500, t, &[run]);
        let got = ask(&world, &get(&(good(route) + none), &key));
        assert_eq!(got.status, 200, "{route:?} {got:?}");
        let got: Value = serde_json::from_str(&got.body).unwrap();
        assert_eq!(
            got,
            sample(&format!("{}.empty", route.schema())),
            "{route:?}"
        );
    }
}

// The full samples of the other routes, but for the runs' below, are what
// their tools print (console/tests/read_contract.rs).
#[test]
fn the_full_sample_of_the_events_is_what_the_route_answers() {
    let world = World::new("events");
    let key = world.key(1, &Right::ALL);
    let got = ask(&world, &get("/v1/events?limit=6", &key));
    let mut got: Value = serde_json::from_str(&got.body).unwrap();
    // It holds the numbers of this test's own files.
    got["next"] = json!("1.4711.13206.0.5f0c7a1e9b3d2468.4712.901.0.a1b2c3d4e5f60718");
    assert_eq!(got, sample("read-events.sample"));
}

// Harm: a reader of runs has logs masked outside the turns, and holds back those
// who read a log, or takes a place that only the answer of a log needs.
#[test]
fn a_run_waits_for_its_turn_to_mask_a_log_and_keeps_no_place() {
    let world = World::new("run-turn");
    let runs = world.key(1, &[Right::Runs]);
    let address = "/v1/runs/work-7-1792485967";
    let log = world.factory.dirs.logs.join(ERR);
    std::fs::write(&log, "one line\n").unwrap();
    let held = world.factory.logs.take("another").ok().unwrap();
    let got = ask(&world, &get(address, &runs));
    assert_eq!(got.status, 503, "{got:?}");
    drop(held);
    let got = ask(&world, &get(address, &runs));
    assert_eq!(got.status, 200, "{got:?}");
    let got: Value = serde_json::from_str(&got.body).unwrap();
    assert_eq!(got["run"]["logs"], json!([{"file": "err", "bytes": 9}]));
    assert_eq!(world.factory.logs.counts(), (0, 0));
    // Its size is known now, so it waits for nobody.
    let _held = world.factory.logs.take("another").ok().unwrap();
    assert_eq!(ask(&world, &get(address, &runs)).status, 200);
}

// Harm: a reader is built on a sample that no factory answers, or meets a
// field that no sample shows. The rows are the samples' own, as the snapshot
// has them, so nothing of a run is lost or renamed on its way.
#[test]
fn the_full_samples_of_the_runs_are_what_the_routes_answer() {
    let world = World::new("full-runs");
    let key = world.key(1, &[Right::Runs]);
    let answer = |address: &str| {
        let got = ask(&world, &get(address, &key));
        assert_eq!(got.status, 200, "{address}: {got:?}");
        serde_json::from_str::<Value>(&got.body).unwrap()
    };
    // This factory has no file of links, and nothing fills a work order.
    let lacks = |have: &Value, schema: &Value| {
        let have = have.as_object().unwrap();
        let fields = schema["properties"].as_object().unwrap().keys();
        let lacks: Vec<String> = fields.filter(|f| !have.contains_key(*f)).cloned().collect();
        lacks
    };
    let not_yet = ["issueUrl", "prUrl", "workOrder"];
    let t = "2026-10-20T08:46:04Z";

    let want = sample("read-run.sample");
    let shape = sample("read-run.schema");
    assert_eq!(lacks(&want["run"], &shape["properties"]["run"]), not_yet);
    let mut run = want["run"].clone();
    for log in run["logs"].as_array_mut().unwrap() {
        let word = log["file"].as_str().unwrap();
        let tail = if word == "transcript" {
            String::new()
        } else {
            format!(".{word}")
        };
        let name = format!("work-12-261020-084604.jsonl{tail}");
        let size = log["bytes"].as_u64().unwrap() as usize;
        let text = "a line of 16 by\n".repeat(size / 16) + &"\n".repeat(size % 16);
        std::fs::write(world.factory.dirs.logs.join(&name), text).unwrap();
        // The snapshot has the size of the file, which is not told.
        *log = json!({"word": word, "name": name, "bytes": 1});
    }
    // One log more, whose file is gone.
    run["logs"]
        .as_array_mut()
        .unwrap()
        .push(json!({"word": "result", "name": ""}));
    // A key that is not of the contract goes no further.
    run["secretKey"] = json!("SECRET");
    world.put_runs(36_500, t, &[&run]);
    let id = want["run"]["id"].as_str().unwrap();
    assert_eq!(answer(&format!("/v1/runs/{id}")), want);

    let want = sample("read-runs.sample");
    let shape = sample("read-runs.schema");
    assert_eq!(lacks(&want, &shape), [""; 0]);
    let mut runs = want["runs"].as_array().unwrap().clone();
    assert_eq!(
        lacks(&runs[0], &shape["properties"]["runs"]["items"]),
        not_yet
    );
    let limit = runs.len();
    let last = runs[limit - 1].clone();
    // One that is left out, and one more than the page holds.
    let mut odd = last.clone();
    odd["outcome"] = json!("a-new-word");
    runs.insert(1, odd);
    runs.push(last);
    world.put_runs(36_500, t, &runs);
    assert_eq!(answer(&format!("/v1/runs?limit={limit}")), want);
}

// Harm: a reader is sent to another project, or one bad file of links costs the runs.
#[test]
fn a_run_has_the_links_that_the_host_made_for_its_repository_and_no_other() {
    let world = World::new("links");
    let key = world.key(1, &[Right::Runs]);
    let t = "2026-10-20T08:46:04Z";
    let run = |n: u64| {
        json!({"id": format!("work-{n}-1792485967"), "kind": "work", "issue": n, "change": n + 1,
            "started": "2026-10-20T08:46:07Z", "outcome": "merged",
            "issueUrl": "https://evil.test/", "prUrl": "https://evil.test/"})
    };
    world.put_runs(36_500, t, &[run(7), run(9)]);
    let dirs = &world.factory.dirs;
    let status = |repo: &str| {
        let text = json!({"repo": repo}).to_string();
        std::fs::write(dirs.live.join("status.json"), text).unwrap();
    };
    let put = |text: &str| {
        std::fs::write(dirs.sessions.join(tehas_core::links::FILE), text).unwrap();
    };
    let both_of = |run: &Value| (run["issueUrl"].clone(), run["prUrl"].clone());
    let links = || {
        let answer = |address: &str| {
            let got = ask(&world, &get(address, &key));
            assert_eq!(got.status, 200, "{address}: {got:?}");
            assert!(!got.body.contains("evil"), "{got:?}");
            serde_json::from_str::<Value>(&got.body).unwrap()
        };
        let list = answer("/v1/runs");
        let one = answer("/v1/runs/work-7-1792485967");
        assert_eq!(both_of(&one["run"]), both_of(&list["runs"][0]));
        assert_eq!(both_of(&list["runs"][1]), (Value::Null, Value::Null));
        both_of(&one["run"])
    };
    let of = |n: u64, link: &str| std::collections::BTreeMap::from([(n, link.to_string())]);
    let file = tehas_core::links::Links {
        repo: "acme/widget".to_string(),
        issues: of(7, "https://good.test/issues/7"),
        changes: of(8, "https://good.test/pull/8"),
    };
    let file = String::from_utf8(file.text()).unwrap();
    let none = (Value::Null, Value::Null);
    status("acme/widget");
    assert_eq!(links(), none);
    put(&file);
    let both = (
        json!("https://good.test/issues/7"),
        json!("https://good.test/pull/8"),
    );
    assert_eq!(links(), both.clone());
    status("acme/other");
    assert_eq!(links(), none);
    std::fs::write(dirs.live.join("status.json"), "{").unwrap();
    assert_eq!(links(), none);
    status("acme/widget");
    for bad in ["", "{", "[]", r#"{"repo":"acme/widget"}"#] {
        put(bad);
        assert_eq!(links(), none, "{bad}");
    }
    // It reads up to the bound, and none past it.
    let most = tehas_core::links::BOUND as usize;
    for (size, want) in [(most, both), (most + 1, none)] {
        put(&(file.clone() + &" ".repeat(size - file.len())));
        assert_eq!(links(), want, "{size}");
    }
}

/// The log of issue 7's run holds this.
fn put_log(world: &World, text: &[u8]) {
    std::fs::write(world.factory.dirs.logs.join(ERR), text).unwrap();
}

/// The answer to a question about that log.
fn ask_log(world: &World, key: &str, query: &str) -> Got {
    ask(world, &get(&(good(Route::Log) + query), key))
}

/// An answer with a log, whole: another field does not read.
#[derive(Debug, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Part {
    api: u8,
    id: String,
    file: String,
    size: usize,
    offset: usize,
    next: Option<usize>,
    text: String,
}

fn read_log(world: &World, key: &str, query: &str) -> Part {
    let got = ask_log(world, key, query);
    assert_eq!(got.status, 200, "{query}: {got:?}");
    serde_json::from_str(&got.body).unwrap()
}

// Harm: a reader is built on a sample that no factory answers.
#[test]
fn the_full_sample_of_a_log_is_what_the_route_answers() {
    let world = World::new("full-log");
    let key = world.key(1, &[Right::Logs]);
    put_log(
        &world,
        b"The first line.\nThe second line.\nThe third line.\n",
    );
    let got = read_log(&world, &key, "?offset=16&bytes=17");
    assert_eq!(
        got,
        serde_json::from_value(sample("read-log.sample")).unwrap()
    );
}

// Harm: a part begins or ends inside a word that is hidden, or is masked by
// itself, and the rest of a secret is in the answer.
#[test]
fn a_log_is_masked_whole_and_each_part_is_cut_from_that() {
    let world = World::new("log-parts");
    let key = world.key(1, &[Right::Logs]);
    let token = format!("ghp_{}", "abcdefghijklmnopqrstuvwxyzABCDEFGHIJ");
    let body = "b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAMwAAAAtz";
    let label = "OPENSSH PRIVATE KEY";
    put_log(
        &world,
        format!(
            "one \u{20ac} {token} \u{1f600}\n-----BEGIN {label}-----\n{body}\n{body}\n\
             -----END {label}-----\n\nlast {token}"
        )
        .as_bytes(),
    );
    let args = json!({"id": "work-7-1792485967", "file": "err"});
    let whole = tools::call(&world.factory.dirs, "factory_log", &args.into()).unwrap();
    let Output::Json(whole) = whole else {
        panic!("it gave a file");
    };
    let whole: Part = serde_json::from_value(whole).unwrap();
    assert_eq!(read_log(&world, &key, ""), whole);
    let text = whole.text.as_str();
    assert!(text.contains("***") && !text.contains(&token), "{text}");
    let hidden = |part: &str| {
        let secret = [&token[4..], body];
        let all = secret.iter().flat_map(|s| s.as_bytes().windows(8));
        let mut all = all.map(|eight| std::str::from_utf8(eight).unwrap());
        !all.any(|eight| part.contains(eight))
    };
    let size = text.len();
    for bytes in [1, 3, 7, 50, size - 1, size, size + 1] {
        let (mut all, mut offset) = (String::new(), 0);
        loop {
            let part = read_log(&world, &key, &format!("?bytes={bytes}&offset={offset}"));
            assert_eq!((part.size, part.offset), (size, offset));
            assert!(hidden(&part.text), "{bytes} at {offset}");
            all += &part.text;
            let Some(next) = part.next else {
                break;
            };
            assert!(next > offset, "{bytes} at {offset}");
            offset = next;
        }
        assert_eq!(all, text, "{bytes}");
    }
    // From any byte on: inside a character it begins at the next one.
    for offset in 0..=size {
        let part = read_log(&world, &key, &format!("?offset={offset}"));
        let from = part.offset;
        assert!((offset..offset + 4).contains(&from), "{offset}");
        assert_eq!(part.text, text[from..], "{offset}");
        assert!(hidden(&text[from..]), "{offset}");
    }
    for past in [size as u64 + 1, u64::MAX] {
        let got = ask_log(&world, &key, &format!("?offset={past}"));
        assert_eq!(got, Got::is(Refusal::PastEnd { size: size as u64 }));
    }
}

// Harm: a reader that asks for the size alone goes round without an end.
#[test]
fn with_0_bytes_a_log_has_its_size_and_nothing_to_read_on() {
    let world = World::new("log-size");
    let key = world.key(1, &[Right::Logs]);
    put_log(&world, "\u{20ac}uro\n".as_bytes());
    for (sent, offset) in [(0, 0), (1, 3), (4, 4), (7, 7)] {
        let got = read_log(&world, &key, &format!("?bytes=0&offset={sent}"));
        let want = json!({"api": 1, "id": "work-7-1792485967", "file": "err", "size": 7,
            "offset": offset, "text": ""});
        assert_eq!(got, serde_json::from_value(want).unwrap(), "{sent}");
    }
    let past = ask_log(&world, &key, "?bytes=0&offset=8");
    assert_eq!(past, Got::is(Refusal::PastEnd { size: 7 }));
    // The tool does not take a 0.
    let args = json!({"id": "work-7-1792485967", "file": "err", "bytes": 0});
    assert!(tools::call(&world.factory.dirs, "factory_log", &args.into()).is_err());
}

// Harm: a reader waits for a log that will not come, or takes one that is
// there and cannot be read for one that never was.
#[test]
fn a_log_that_is_not_given_says_why() {
    let world = World::new("no-log");
    let key = world.key(1, &[Right::Logs]);
    let logs = world.factory.dirs.logs.clone();
    let at = |id: &str, file: &str| ask(&world, &get(&format!("/v1/runs/{id}/logs/{file}"), &key));
    let kept = "work-7-1792485967";
    assert_eq!(
        at("work-9-1792485967", "err"),
        Got::is(Refusal::NoRun { days: 30 })
    );
    // One that this run has not, and one that no run of its kind has.
    for file in ["transcript", "progress"] {
        let none = Refusal::NoLog { logs: vec!["err"] };
        assert_eq!(at(kept, file), Got::is(none), "{file}");
    }
    // The cycle that runs is found by its start, and its log by its name.
    put_log(&world, b"runs\n");
    let running = std::fs::read_to_string(world.factory.dirs.live.join("running.json")).unwrap();
    let running: Value = serde_json::from_str(&running).unwrap();
    let cycle = format!("work-7-{}", running["cycles"][0]["startedAt"]);
    let got: Value = serde_json::from_str(&at(&cycle, "err").body).unwrap();
    assert_eq!(
        (&got["id"], &got["text"]),
        (&json!(cycle), &json!("runs\n"))
    );

    let file = std::fs::File::create(logs.join(ERR)).unwrap();
    file.set_len(crate::logs::LOG_MAX + 1).unwrap();
    assert_eq!(at(kept, "err"), Got::is(Refusal::LogTooLarge));
    put_log(&world, &vec![b'\n'; crate::logs::LINES_MAX + 1]);
    assert_eq!(at(kept, "err"), Got::is(Refusal::LogTooLarge));
    std::fs::remove_file(logs.join(ERR)).unwrap();
    let none = || Got::is(Refusal::NoSource(Source::Logs));
    assert_eq!(at(kept, "err"), none());
}

// Harm: a name in the runs' file, or a link in the folder, opens a file of
// the host that is no log of the run.
#[test]
fn nothing_but_a_log_of_the_run_is_opened() {
    let world = World::new("log-names");
    let key = world.key(1, &[Right::Logs]);
    let logs = world.factory.dirs.logs.clone();
    std::fs::write(world.root.join("outside"), "SECRET").unwrap();
    std::fs::write(logs.join("work-8-261021-100000.jsonl.err"), "SECRET").unwrap();
    std::fs::remove_file(logs.join(ERR)).unwrap();
    std::os::unix::fs::symlink(world.root.join("outside"), logs.join(ERR)).unwrap();
    for name in [
        ERR,
        "../outside",
        "dispatch.log",
        "work-8-261021-100000.jsonl.err",
        "",
    ] {
        let run = json!({"id": "work-7-1792485967", "kind": "work", "issue": 7,
            "started": iso(now() - 600), "logs": [{"word": "err", "name": name, "bytes": 6}]});
        world.put_runs(30, &iso(now()), &[run]);
        let got = ask_log(&world, &key, "");
        assert_eq!(got, Got::is(Refusal::NoSource(Source::Logs)), "{name}");
    }
}

// Harm: the text of a log, which can hold a repository's code and what the
// models wrote, reaches a key that has not the right to read it.
#[test]
fn the_text_of_a_log_is_in_no_answer_of_another_route() {
    let world = World::new("log-right");
    put_log(&world, b"a line that only a log has\n");
    let logs = world.key(1, &[Right::Logs]);
    assert!(ask_log(&world, &logs, "").body.contains("only a log has"));
    let others = [Right::Status, Right::Events, Right::Runs];
    let others = world.key(2, &others);
    for route in Route::ALL {
        let got = ask(&world, &get(&good(route), &others));
        assert_eq!(got.status, if route == Route::Log { 403 } else { 200 });
        assert!(!got.body.contains("only a log has"), "{route:?}");
    }
}

// Harm: slow readers of logs fill the memory, or a read that masks nothing
// waits for those that do.
#[test]
fn an_answer_with_a_log_has_a_place_and_no_other_has_one() {
    let world = World::new("log-places");
    let keys = [1, 2, 3, 4, 5].map(|n| world.key(n, &Right::ALL));
    let head = |key: &str| get(&good(Route::Log), key);
    let respond = |head: &str| respond(&world.factory, head.as_bytes(), now(), |_| Ok(())).0;
    // The size of the run's log is taken here, and known from then on.
    assert_eq!(respond(&get(&good(Route::Run), &keys[0])).status, 200);
    let mut held = Vec::new();
    for key in &keys[..4] {
        held.extend([respond(&head(key)), respond(&head(key))]);
    }
    assert!(held.iter().all(|answer| answer.status == 200));
    assert_eq!(world.factory.logs.counts(), (8, 0));
    assert_eq!(ask(&world, &head(&keys[0])), Got::is(Refusal::TooMany));
    assert_eq!(ask(&world, &head(&keys[4])), Got::is(Refusal::Busy));
    // What has no log in its answer needs no place.
    for route in Route::ALL.into_iter().filter(|r| *r != Route::Log) {
        assert_eq!(respond(&get(&good(route), &keys[0])).status, 200);
    }
    // The bytes that are sent still hold it.
    let sent = held.pop().unwrap().bytes(0);
    assert_eq!(world.factory.logs.counts(), (8, 0));
    drop(sent);
    assert_eq!(world.factory.logs.counts(), (7, 0));
    held.clear();
    // The key that was refused has the next turn, whoever asks.
    assert_eq!(respond(&head(&keys[4])).status, 200);
    // Neither a refusal nor a log that is not there keeps one, and none of
    // them waits for a turn.
    let taken = world.factory.logs.take("x").ok().unwrap();
    let kept = [
        respond(&get("/v1/runs/work-9-1792485967/logs/err", &keys[0])),
        respond(&get("/v1/runs/work-7-1792485967/logs/console", &keys[0])),
        respond(&get("/v1/runs/work-7-1792485967/logs/x", &keys[0])),
    ];
    assert_eq!(kept.map(|answer| answer.status), [404, 404, 400]);
    drop(taken);
    let past = respond(&get(&(good(Route::Log) + "?offset=9"), &keys[0]));
    assert_eq!((past.status, world.factory.logs.counts()), (400, (0, 0)));
}

// Harm: a key that was taken out, or has ended, reads by the claim it had.
#[test]
fn a_claim_opens_nothing_for_a_key_that_is_removed_or_has_ended() {
    let world = World::new("log-claims");
    let ends = now() + 60;
    let keys = [1, 2].map(|n| world.key_until(n, &[Right::Logs], ends));
    let mut held = Vec::new();
    for id in ["a", "b", "c", "d"] {
        held.extend([0; 2].map(|_| world.factory.logs.take(id).ok().unwrap().1));
    }
    let ask = |key: &str, at: i64| {
        let head = get(&good(Route::Log), key);
        Got::of(respond(&world.factory, head.as_bytes(), at, |_| Ok(())).0)
    };
    for key in &keys {
        assert_eq!(ask(key, ends - 1), Got::is(Refusal::Busy));
    }
    held.clear();
    world.remove(1);
    assert_eq!(ask(&keys[0], ends - 1), Got::is(Refusal::NoKey));
    let ended = Refusal::KeyEnded { ended: ends };
    assert_eq!(ask(&keys[1], ends), Got::is(ended));
    assert_eq!(world.factory.logs.counts(), (0, 0));
}
