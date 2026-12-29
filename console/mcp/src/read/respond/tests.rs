use super::*;
use crate::read::refusal::Source;
use crate::read::routes::Route;
use crate::read::world::{get, World};
use crate::tools::{self, Output};
use serde_json::{json, Value};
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
        let text = String::from_utf8(answer.bytes(1_800_000_000)).unwrap();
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
    route.address().replace("{n}", "7")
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
        Route::Stop => Right::Runs,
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
        // Their routes come with a later part of this release.
        "/v1/runs",
        "/v1/runs/work-7-1792485967",
        "/v1/runs/work-7-1792485967/logs/err",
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
    is(Route::Stop, Source::Runs);
    std::fs::remove_file(&runs).unwrap();
    is(Route::Stop, Source::Runs);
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
        get("/v1/status", &planted),
        get("/v1/status", &key).replacen("GET", &planted, 1),
        get("/v1/status", &key) + &format!("\r\nOrigin: {planted}"),
        get("/v1/status", &key) + &format!("\r\n{planted}: {planted}"),
        get("/v1/status", &key) + &format!("\r\n{planted}"),
        format!("{planted} {planted} {planted}\r\n{planted}"),
    ];
    for head in heads {
        let got = ask(&world, &head);
        let text = got.head + &got.body;
        for part in [&planted, &key, &key[7..15], &key[16..36], "Zq"] {
            assert!(!text.contains(part), "{} has a part of it", got.status);
        }
    }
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
    let head = json!({"api": 1, "days": 36_500, "generatedAt": t,
        "sessions": tehas_core::snapshot::SESSIONS_SHAPE});
    let run = json!({"id": "work-7-1792485967", "kind": "work", "issue": 7,
        "started": "2026-10-20T08:46:07Z", "outcome": "refused"});
    let runs = dirs.sessions.join(crate::snapshot::FILE);
    std::fs::write(runs, format!("{head}\n{run}\n")).unwrap();
    for route in Route::ALL {
        let got = ask(&world, &get(&good(route), &key));
        assert_eq!(got.status, 200, "{route:?} {got:?}");
        let got: Value = serde_json::from_str(&got.body).unwrap();
        assert_eq!(
            got,
            sample(&format!("{}.empty", route.schema())),
            "{route:?}"
        );
    }
}

// The full samples of the other routes are what their tools print
// (console/tests/read_contract.rs).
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
