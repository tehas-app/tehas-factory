//! Laws of a plugin's JavaScript in the operator (plugin spec 2.0.0, part
//! 1): real drivers and small ones, joined, loaded into the pinned engine
//! and run through the door under a run's limits.
//!
//! The engine's bytes are a release's, 14 MB that no checkout holds. The
//! laws run where `TEHAS_ENGINE` names the file, and say that they were
//! skipped where it is unset — said loudly, and where
//! `TEHAS_ENGINE_REQUIRED` is set the run stops instead: a green suite
//! whose engine laws never ran is an oracle that answered nothing, and
//! a host that must run them says so.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use serde_json::{json, Value};
use tehas_core::plugin::door::{self, Answer, Ask, Cause, Code, Grant};
use tehas_operator::service::{cred_of, Peer, Service};
use tehas_operator::Operator;

const ENTRY: &str = "dist/driver/main.js";

/// One door for every law, since the engine takes long to compile.
fn door_with_engine() -> Option<&'static (Service, PathBuf)> {
    static DOOR: OnceLock<Option<(Service, PathBuf)>> = OnceLock::new();
    DOOR.get_or_init(|| {
        let Some(engine) = std::env::var_os("TEHAS_ENGINE") else {
            if std::env::var_os("TEHAS_ENGINE_REQUIRED").is_some_and(|v| v != "0") {
                panic!(
                    "TEHAS_ENGINE names no engine while TEHAS_ENGINE_REQUIRED demands one: \
                     the JavaScript laws would answer nothing and be read as green"
                );
            }
            eprintln!(
                "SKIPPED: TEHAS_ENGINE names no engine: the JavaScript laws of part 1 \
                 ran NOT, this suite says nothing of the engine"
            );
            return None;
        };
        // Kept until the tests end: a static is never dropped.
        let op = tempfile::tempdir().expect("the operator's place").keep();
        fs::set_permissions(&op, fs::Permissions::from_mode(0o700)).expect("0700");
        let (_ours, theirs) = UnixStream::pair().expect("a connection");
        let me = cred_of(&theirs).expect("the kernel reads its peer");
        let service = Service::new(
            Operator::new(8).expect("an operator"),
            Peer::new(me.uid, "law".into(), "lawgrp".into(), me.gid),
            String::new(),
            op.clone(),
        );
        service
            .open_engine(Path::new(&engine))
            .expect("the pinned engine opens");
        Some((service, op))
    })
    .as_ref()
}

/// The files of a driver, each a name in `dist/driver/`.
fn driver(files: &[(&str, &str)]) -> Code {
    Code::Script {
        entry: ENTRY.to_string(),
        files: files
            .iter()
            .map(|(name, text)| (format!("dist/driver/{name}"), text.to_string()))
            .collect(),
    }
}

/// The door's answer to one run of `code`. `plugin` is the law's own, since
/// a plugin has one run at a time.
fn ask(service: &Service, plugin: &str, code: Code, change: impl FnOnce(&mut Ask)) -> Answer {
    let mut ask = Ask::new(
        plugin.to_string(),
        Vec::new(),
        30_000,
        json!({"trigger": "once"}).to_string(),
        code,
    );
    change(&mut ask);
    let (mut ours, mut theirs) = UnixStream::pair().expect("the ask's connection");
    let (gift, _calls) = UnixStream::pair().expect("the run's channel");
    std::thread::scope(|scope| {
        scope.spawn(|| service.handle(&mut theirs));
        match door::ask(&mut ours, &ask, &gift, Duration::from_secs(60)) {
            Ok(bytes) => Answer::Returned(bytes),
            Err(stopped) => Answer::of(&stopped),
        }
    })
}

fn returned(answer: Answer) -> Value {
    match answer {
        Answer::Returned(bytes) => serde_json::from_slice(&bytes).expect("the answer is JSON"),
        other => panic!("the run did not return: {other:?}"),
    }
}

/// A run that failed with words that say `why`.
fn failed(answer: Answer, why: &str) {
    match answer {
        Answer::Failed(got) => assert!(got.contains(why), "{got:?} does not say {why:?}"),
        other => panic!("the run did not fail: {other:?}"),
    }
}

/// tehas-plugin-hoststats v0.2.4 as it was released: its driver copies the
/// host feed to its output.
#[test]
fn the_hoststats_plugin_copies_its_feed() {
    let Some((service, _)) = door_with_engine() else {
        return;
    };
    let code = driver(&[
        ("main.js", include_str!("../engine_laws/hoststats/main.js")),
        ("host.js", include_str!("../engine_laws/hoststats/host.js")),
    ]);
    let feed = tempfile::tempdir().expect("the feeds");
    fs::write(feed.path().join("host.json"), "{\"load\":1}").expect("the feed stands");
    let got = ask(service, "hoststats", code.clone(), |a| {
        a.grants = vec![Grant::Feed("host".into())];
        a.feed = Some(feed.path().to_path_buf());
    });
    assert_eq!(returned(got), json!({"state": "ok", "bytes": 10}));
    // With no grant the plugin itself says what the operator refused.
    let got = returned(ask(service, "hoststats", code, |_| ()));
    assert_eq!(got["state"], "failed");
    assert!(
        got["why"]
            .as_str()
            .is_some_and(|w| w.contains("not-granted")),
        "{got}"
    );
}

/// tehas-plugin-example v0.1.33 as it was released, whose driver is five
/// files: its run by hand writes a greeting, and its timed run, which wants
/// a module the ask did not carry, is refused by name.
#[test]
fn the_example_plugin_greets() {
    let Some((service, _)) = door_with_engine() else {
        return;
    };
    let code = driver(&[
        ("main.js", include_str!("../engine_laws/example/main.js")),
        ("hello.js", include_str!("../engine_laws/example/hello.js")),
        (
            "identity.js",
            include_str!("../engine_laws/example/identity.js"),
        ),
        ("nota.js", include_str!("../engine_laws/example/nota.js")),
        ("score.js", include_str!("../engine_laws/example/score.js")),
    ]);
    let got = returned(ask(service, "example", code.clone(), |_| ()));
    assert_eq!(got["message"], "Hello, world");
    let timed = ask(service, "example", code, |a| {
        a.ctx = json!({"trigger": "clock", "clock": {"word": "daily@06:00", "due": "2026-12-15T05:00:00Z", "local": "2026-12-15T06:00", "zone": "Europe/Helsinki", "missed": 1}}).to_string();
    });
    failed(timed, "wasm.load");
}

/// What joining keeps of a module's meaning, as the engine runs it.
#[test]
fn joined_files_mean_what_they_meant_apart() {
    let Some((service, _)) = door_with_engine() else {
        return;
    };
    let code = driver(&[
        (
            "main.js",
            r#"
import anonymous, { count, next as step, Point } from "./a.js";
import * as all from "./a.js";
import * as tehas from "tehas";
export * from "./b.js";
export { own as renamed } from "./b.js"
const local = "main"
export default class Named {}
export function run() {
  let held = "no";
  try { all.count = 5; } catch (e) { held = e.constructor.name; }
  return JSON.stringify({
    name: anonymous.name, count, step: [step(), step()], local, point: new Point(2).x,
    keys: Object.keys(all).sort(), held, proto: Object.getPrototypeOf(all),
    tehas: Object.keys(tehas).sort(), self: this === undefined,
  });
}
"#,
        ),
        (
            "a.js",
            r#"
import { shared } from "./b.js";
const local = "a";
let calls = 0;
export const count = shared.length;
function bump() { calls += 1; return local + calls; }
export { bump as next };
export class Point { constructor(x) { this.x = x; } }
export default function () {}
"#,
        ),
        (
            "b.js",
            "export const shared = [1, 2, 3], own = 1;\nexport default 7;\n",
        ),
    ]);
    assert_eq!(
        returned(ask(service, "joined", code, |_| ())),
        json!({
            "name": "default", "count": 3, "step": ["a1", "a2"], "local": "main", "point": 2,
            "keys": ["Point", "count", "default", "next"], "held": "TypeError", "proto": null,
            "tehas": ["fs", "git", "log", "model", "run", "wasm"], "self": true,
        })
    );
}

/// Each way a driver goes wrong ends its own run, with its reason.
#[test]
fn a_driver_that_goes_wrong_says_why() {
    let Some((service, _)) = door_with_engine() else {
        return;
    };
    let run = |plugin: &str, body: &str| {
        let text =
            format!("import {{ fs }} from \"tehas\";\nexport function run(ctx) {{ {body} }}\n");
        ask(service, plugin, driver(&[("main.js", &text)]), |a| {
            a.timeout_ms = 2_000
        })
    };
    failed(
        run("throws", "throw new TypeError(\"no such thing\");"),
        "TypeError: no such thing",
    );
    failed(run("host", "fs.read(\"/product/x\");"), "NotGranted");
    failed(
        run("promise", "return Promise.resolve(\"{}\");"),
        "run answered a promise",
    );
    failed(run("object", "return { a: 1 };"), "run answered no text");
    failed(
        ask(
            service,
            "syntax",
            driver(&[("main.js", "export const run = ;")]),
            |_| (),
        ),
        "dist/driver/main.js: it does not parse",
    );
    assert_eq!(run("loops", "for (;;) {}"), Answer::Trapped(Cause::Time));
    assert_eq!(
        run(
            "hoards",
            "const a = []; for (;;) a.push(new Uint8Array(1 << 20).fill(1));"
        ),
        Answer::Trapped(Cause::Memory)
    );
    // The door and its engine are as they were.
    assert_eq!(returned(run("after", "return \"1\";")), json!(1));
    assert_eq!(service.running(), 0);
}

/// Nothing of one run is there in the next, and a run's steady clock counts
/// its own reads, not the host's time.
#[test]
fn every_run_starts_afresh() {
    let Some((service, _)) = door_with_engine() else {
        return;
    };
    let code = driver(&[(
        "main.js",
        "globalThis.n = (globalThis.n ?? 0) + 1;\nexport const run = () => JSON.stringify([globalThis.n, performance.now(), Math.random(), Date.now()]);\n",
    )]);
    let one = returned(ask(service, "afresh", code.clone(), |_| ()));
    std::thread::sleep(Duration::from_millis(30));
    let two = returned(ask(service, "afresh", code, |_| ()));
    assert_eq!(
        (&one[0], &two[0]),
        (&json!(1), &json!(1)),
        "state crossed two runs"
    );
    assert_eq!(one[1], two[1], "the steady clock read the host's time");
    assert_ne!(one[2], two[2], "two runs drew the same random number");
    assert!(one[3].as_u64() < two[3].as_u64(), "the date stands still");
}

/// With no engine an ask of a script is no answer, and says so.
#[test]
fn with_no_engine_a_script_is_no_answer() {
    let op = tempfile::tempdir().expect("the operator's place");
    let (_ours, theirs) = UnixStream::pair().expect("a connection");
    let me = cred_of(&theirs).expect("the kernel reads its peer");
    let service = Service::new(
        Operator::new(1).expect("an operator"),
        Peer::new(me.uid, "law".into(), "lawgrp".into(), me.gid),
        String::new(),
        op.path().to_path_buf(),
    );
    let code = || driver(&[("main.js", "export const run = () => \"1\";\n")]);
    failed(
        ask(&service, "law", code(), |_| ()),
        "the JavaScript engine is not ready",
    );
    let missing = service.open_engine(&op.path().join("engine.wasm"));
    assert!(missing.is_err());
    failed(ask(&service, "law", code(), |_| ()), "does not read");
    assert_eq!(service.started(), 0);
}

/// What a host call answers or throws is of the plugin's own built-ins, as
/// the published types say: an `Error` with its `payload`, an `Array` of
/// plain objects, a `Uint8Array`.
#[test]
fn a_hosts_answers_are_the_plugins_own_kinds() {
    let Some((service, _)) = door_with_engine() else {
        return;
    };
    let code = driver(&[(
        "main.js",
        r#"
import { fs } from "tehas";
const thrown = (f) => {
  try { f(); } catch (e) { return [e instanceof Error, e instanceof TypeError, e.payload?.tag ?? null]; }
};
export function run() {
  fs.write("/out/a", new TextEncoder().encode("hi"));
  const all = fs.list("/out", false), back = fs.read("/out/a");
  return JSON.stringify({
    refused: thrown(() => fs.read("/product/x")),
    wrong: thrown(() => fs.read(Symbol())),
    list: [all instanceof Array, all[0] instanceof Object, all[0].path, all[0].kind],
    bytes: [back instanceof Uint8Array, new TextDecoder().decode(back)],
    whole: Object.isFrozen(fs),
  });
}
"#,
    )]);
    assert_eq!(
        returned(ask(service, "kinds", code, |_| ())),
        json!({
            "refused": [true, false, "not-granted"], "wrong": [true, true, null],
            "list": [true, true, "/out/a", "file"], "bytes": [true, "hi"], "whole": true,
        })
    );
}
