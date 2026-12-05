//! The vetting of a plugin's `dist/` reads what each call needs before
//! anything runs (`tehas_core::plugin::dist::covers`); a run is held to its
//! grants on every call (`Grants`). The two agree: for each function of the
//! world and each grant alone, vetting lets a call pass exactly when some
//! path or name of that call gets through at run time.

use tehas_core::plugin::{dist, manifest};
use tehas_plugin_api::grant::{Access, Grant, Grants, Live, Name, RunPath};

const FUNCTIONS: &str = include_str!("../../../api/wit/functions.txt");

/// A path under each root a run has, for the `fs` calls.
const PATHS: [&str; 6] = [
    "/out/a",
    "/state/a",
    "/product/a",
    "/feed/host.json",
    "/live/status.json",
    "/given/1/a",
];

/// The module the manifest lists, for `wasm.load`.
const MODULE: &str = "score";

/// Whether a call of `interface.function` gets through `g` for some path or
/// name. A function no grant holds back (`log`, `run.module`, a module's
/// methods) always does.
fn at_run_time(g: &Grants, interface: &str, function: &str) -> bool {
    let fs = |access| {
        PATHS
            .iter()
            .any(|p| g.fs(&RunPath::parse(p).unwrap(), access).is_ok())
    };
    match (interface, function) {
        ("fs", "read" | "list" | "stat") => fs(Access::Read),
        ("fs", "write" | "remove") => fs(Access::Write),
        ("git", _) => g.git().is_ok(),
        ("model", "chat") => g.model().is_ok(),
        ("wasm", "load") => g.module(MODULE).is_ok(),
        ("wasm", _) | ("run", "module") | ("log", "log") => true,
        other => panic!("no run-time reading of {other:?}: add one with the function"),
    }
}

/// Each ask alone, with the grants it gives a run, and whether the manifest
/// lists the module.
fn each_ask() -> Vec<(Vec<&'static str>, bool, Vec<Grant>)> {
    let name = |n: &str| Name::parse(n).unwrap();
    vec![
        (vec![], false, vec![]),
        (vec!["product"], false, vec![Grant::Product]),
        (vec!["history"], false, vec![Grant::History]),
        (vec!["keep"], false, vec![Grant::Keep]),
        (vec!["model:100"], false, vec![Grant::Model { tokens: 100 }]),
        (vec!["model:images"], false, vec![]),
        (vec!["feed:host"], false, vec![Grant::Feed(name("host"))]),
        (vec!["live:status"], false, vec![Grant::Live(Live::Status)]),
        (vec!["files"], false, vec![Grant::Files { issues: 1 }]),
        (vec!["cycles"], false, vec![]),
        (vec!["issues"], false, vec![]),
        (vec!["pages"], false, vec![]),
        (vec!["industry:logs"], false, vec![]),
        (vec![], true, vec![Grant::Module(name(MODULE))]),
    ]
}

#[test]
fn vetting_and_the_run_agree_on_what_each_call_needs() {
    let mut differ = Vec::new();
    for (asks, module, grants) in each_ask() {
        let mut m = serde_json::json!({
            "plugin": 2, "spec": "2.0.0-r8", "name": "demo", "label": "Demo",
            "asks": asks, "timeout": 60, "driver": "dist/driver/main.js"
        });
        if module {
            m["wasm"] = serde_json::json!({MODULE: {"path": "dist/wasm/score.wasm"}});
        }
        let m = manifest::read(m.to_string().as_bytes(), "demo").unwrap();
        let g = Grants::new(grants);
        for line in FUNCTIONS
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
        {
            let (interface, function) = line.split_once('.').unwrap();
            let vetted = dist::covers(&m, interface, function);
            if vetted != at_run_time(&g, interface, function) {
                differ.push(format!(
                    "{line} with {asks:?} (module {module}): vetting says {vetted}"
                ));
            }
        }
    }
    assert!(differ.is_empty(), "{differ:#?}");
}
