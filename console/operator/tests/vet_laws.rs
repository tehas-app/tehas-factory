//! The vetting the operator answers for `tehas plugin check` and `tehas
//! plugin review` (plugin spec 2.0.0, part 3; part 1.1 for the modules):
//! what `tehas-operator vet <dir>` keeps and refuses, the one object it
//! prints, and its exit. The audit of part 1.1 is held here against the
//! modules a toolchain emits: their imports against the list of part 1.1,
//! their features, and the name section a stripped module lacks. Each law
//! goes red when the check it names is dropped.

use serde_json::Value;
use std::path::Path;
use std::process::{Command, Output};
use tehas_operator::vet;
use wasm_encoder::{
    Component, EntityType, ImportSection, Module, NameSection, TypeSection, ValType,
};

fn operator(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tehas-operator"))
        .args(args)
        .output()
        .expect("the program runs")
}

/// A module's bytes: the imports it declares (each of type `(i32) -> ()`),
/// and its name section unless `named` is false.
fn module(imports: &[(&str, &str)], named: bool) -> Vec<u8> {
    let mut m = Module::new();
    let mut types = TypeSection::new();
    types.ty().function([ValType::I32], []);
    m.section(&types);
    if !imports.is_empty() {
        let mut is = ImportSection::new();
        for (at, name) in imports {
            is.import(at, name, EntityType::Function(0));
        }
        m.section(&is);
    }
    if named {
        let mut ns = NameSection::new();
        ns.module("score");
        m.section(&ns);
    }
    m.finish()
}

/// The imports part 1.1 allows: `env.abort` and the null WASI preview 1.
const ALLOWED: [(&str, &str); 5] = [
    ("env", "abort"),
    ("wasi_snapshot_preview1", "fd_write"),
    ("wasi_snapshot_preview1", "random_get"),
    ("wasi_snapshot_preview1", "clock_time_get"),
    ("wasi_snapshot_preview1", "proc_exit"),
];

/// Part 1.1 keeps a module of the imports it names, of the features
/// wasmtime runs by default, and with its name section: the audit is what
/// refuses the rest, so it must not refuse this.
#[test]
fn a_module_of_the_imports_and_features_of_part_1_1_is_kept() {
    assert_eq!(
        vet::audit(&module(&ALLOWED, true), false),
        Vec::<String>::new()
    );
    assert_eq!(vet::audit(&module(&[], true), false), Vec::<String>::new());
}

/// A stripped module is refused: its name is what the logs and the audit
/// name it by, and a build that strips is not the build vetting read.
#[test]
fn a_module_without_a_name_section_is_refused() {
    assert_eq!(
        vet::audit(&module(&ALLOWED, false), false),
        ["has no name section: a stripped module is refused"]
    );
}

/// Only the imports of part 1.1: `env.abort` and the four calls of the
/// null WASI preview 1. A socket, a file of the environment, or a call
/// from anywhere else is refused by its name.
#[test]
fn a_module_that_imports_beyond_the_list_is_refused() {
    for (at, name, why) in [
        (
            "wasi_snapshot_preview1",
            "sock_recv",
            "imports wasi_snapshot_preview1.sock_recv, which part 1.1 does not allow",
        ),
        (
            "wasi_snapshot_preview1",
            "path_open",
            "imports wasi_snapshot_preview1.path_open, which part 1.1 does not allow",
        ),
        (
            "env",
            "fd_write",
            "imports env.fd_write, which part 1.1 does not allow",
        ),
    ] {
        let bytes = module(&[("env", "abort"), (at, name)], true);
        assert_eq!(vet::audit(&bytes, false), [why], "{at}.{name}");
    }
}

/// Threads, shared memory and memory64 are refused: the operator runs one
/// module on one thread and gives it no other's memory. A module that
/// holds or imports either does not even validate against the features of
/// part 1.1, and bytes that validate to nothing are refused as such.
#[test]
fn a_module_of_a_refused_feature_or_that_does_not_validate_is_refused() {
    // Not bytes a decoder reads at all.
    assert!(vet::audit(b"\0asm\x01\0\0\0nonsense", false)[0].starts_with("does not validate:"));
    assert_eq!(
        vet::audit(b"no", false),
        ["not a WebAssembly module: too short for a header"]
    );
    assert_eq!(
        vet::audit(b"plain text", false),
        ["not a WebAssembly module: no header wasmtime reads"]
    );
    // Shared memory, and a 64-bit memory, are outside the features the
    // audit validates against.
    let shared = shared_memory(true);
    assert!(
        vet::audit(&shared, false)[0].contains("shared"),
        "{:?}",
        vet::audit(&shared, false)
    );
    let big = shared_memory(false);
    assert!(
        vet::audit(&big, false)[0].contains("64-bit"),
        "{:?}",
        vet::audit(&big, false)
    );
}

/// A module of a memory section that is shared, or 64-bit.
fn shared_memory(shared: bool) -> Vec<u8> {
    let mut m = Module::new();
    m.section(&{
        use wasm_encoder::{MemorySection, MemoryType};
        let mut ms = MemorySection::new();
        ms.memory(MemoryType {
            minimum: 1,
            maximum: None,
            memory64: !shared,
            shared,
            page_size_log2: None,
        });
        ms
    });
    let mut ns = NameSection::new();
    ns.module("score");
    m.section(&ns);
    m.finish()
}

/// Only an adapter's one module is a component (part 10.1); a component
/// among the core modules, or a core module where the adapter's component
/// stands, is refused by its header alone.
#[test]
fn a_component_stands_only_where_the_adapter_names_one() {
    let component = Component::new().finish();
    let core = module(&[], true);
    assert_eq!(vet::audit(&component, true), Vec::<String>::new());
    assert_eq!(
        vet::audit(&core, true),
        ["a core module where the adapter's component stands"]
    );
    assert_eq!(
        vet::audit(&component, false),
        ["a component, which only an adapter's one module may be"]
    );
}

/// The point the poll's gate asks: the hook that stands before a cycle
/// starts, whose entry the door compiles as a component.
const GATE: &str = "hook:before:cycle.started";

/// A component's bytes, from the repository's own probe: a real component
/// of the plugin world, committed compiled beside these laws, the way a
/// componentize-js build stands at a plugin's hook entry.
fn component() -> Vec<u8> {
    include_bytes!("service_laws/probe.wasm").to_vec()
}

/// The manifest of a gated plugin: its hook at the point names `entry`,
/// which its `wasm` list holds beside the core module `score`.
fn gated_manifest(entry: &str) -> String {
    serde_json::json!({
        "plugin": 2, "spec": "2.0.0-r8", "name": "demo", "label": "Demo",
        "asks": ["product", GATE], "timeout": 60, "driver": "dist/driver/main.js",
        "hooks": [{"at": GATE, "entry": entry}],
        "wasm": {"gate": {"path": entry}, "score": {"path": "dist/wasm/score.wasm"}},
    })
    .to_string()
}

/// The folder of the gated plugin above: the driver's text, the module at
/// the hook's entry, and the core module beside it.
fn gated_plugin(d: &Path, entry: &str, gate: &[u8], score: &[u8]) {
    std::fs::write(d.join("tehas-plugin.json"), gated_manifest(entry)).unwrap();
    std::fs::create_dir_all(d.join("dist/driver")).unwrap();
    std::fs::create_dir_all(d.join("dist/wasm")).unwrap();
    std::fs::write(
        d.join("dist/driver/main.js"),
        "export function run(c) { return c; }\n",
    )
    .unwrap();
    std::fs::write(d.join(entry), gate).unwrap();
    std::fs::write(d.join("dist/wasm/score.wasm"), score).unwrap();
}

/// What the answer said of one audited file: whether it kept it, the
/// whys it named, and the sha256 of the bytes it read.
fn audited(text: &str, file: &str) -> (bool, Vec<String>, String) {
    let j: Value = serde_json::from_str(text).unwrap();
    let e = j["audited"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["file"] == file)
        .unwrap_or_else(|| panic!("no audited entry for {file} in {text}"));
    (
        e["ok"].as_bool().unwrap(),
        e["whys"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| w.as_str().unwrap().to_string())
            .collect(),
        e["sha256"].as_str().unwrap().to_string(),
    )
}

/// The gate runs a component: the module at the hook's entry is a
/// componentize-js component the door compiles and drives (the gate laws
/// of `gate_real_laws` hand the door these very bytes). Vetting must
/// audit it as the component the gate's ask carries, or no such hook can
/// ever be vetted. The core module beside it stays a core module.
#[test]
fn a_gate_hook_component_in_the_list_is_audited_as_a_component() {
    let d = tehas_core::testdir::TestDir::new("operator-vet-gate-component");
    let entry = "dist/wasm/gate.wasm";
    gated_plugin(&d, entry, &component(), &module(&ALLOWED, true));
    let out = operator(&["vet", &d.to_string_lossy()]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).unwrap();
    let (ok, whys, sha) = audited(&text, entry);
    assert!(ok, "kept as the component the gate runs: {whys:?}");
    assert_eq!(sha, tehas_core::sum::sha256_hex(&component()));
    assert!(audited(&text, "dist/wasm/score.wasm").0);
}

/// The one place a listed module stands as a component is the gate
/// hook's entry: the same component listed under a JavaScript hook is
/// refused as what part 1.1 says of a component elsewhere, and the core
/// module beside it is kept.
#[test]
fn a_component_not_at_the_gate_entry_is_refused() {
    let d = tehas_core::testdir::TestDir::new("operator-vet-listed-component");
    std::fs::create_dir_all(d.join("dist/hook")).unwrap();
    std::fs::write(
        d.join("dist/hook/before.js"),
        "export function run(c) { return c; }\n",
    )
    .unwrap();
    gated_plugin(
        &d,
        "dist/wasm/gate.wasm",
        &component(),
        &module(&ALLOWED, true),
    );
    // The hook runs JavaScript now: the listed component stands as an
    // ordinary module, where only a core module may stand.
    std::fs::write(
        d.join("tehas-plugin.json"),
        serde_json::json!({
            "plugin": 2, "spec": "2.0.0-r8", "name": "demo", "label": "Demo",
            "asks": ["product", GATE], "timeout": 60, "driver": "dist/driver/main.js",
            "hooks": [{"at": GATE, "entry": "dist/hook/before.js"}],
            "wasm": {"gate": {"path": "dist/wasm/gate.wasm"},
                     "score": {"path": "dist/wasm/score.wasm"}},
        })
        .to_string(),
    )
    .unwrap();
    let out = operator(&["vet", &d.to_string_lossy()]);
    assert_eq!(out.status.code(), Some(1));
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(
        audited(&text, "dist/wasm/gate.wasm").1,
        ["a component, which only an adapter's one module may be"]
    );
    assert!(audited(&text, "dist/wasm/score.wasm").0);
}

/// A core module standing at the gate hook's entry is refused at vetting,
/// with the audit's words naming the reason: the door runs that entry as
/// a component, and bytes that are no component answer no gate. Before
/// this law such a plugin passed vetting and failed only at the gate.
#[test]
fn a_core_module_at_the_gate_entry_is_refused() {
    let d = tehas_core::testdir::TestDir::new("operator-vet-gate-core");
    let entry = "dist/wasm/gate.wasm";
    gated_plugin(&d, entry, &module(&ALLOWED, true), &module(&ALLOWED, true));
    let out = operator(&["vet", &d.to_string_lossy()]);
    assert_eq!(out.status.code(), Some(1));
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(
        audited(&text, entry).1,
        ["a core module where the adapter's component stands"]
    );
}

/// Pad `b` to `len` bytes with a custom section: id 0, its size in
/// LEB128, a short name, then zeros. A decoder reads it in a module and
/// in a component alike, so the audit keeps the bytes it pads.
fn pad(b: &mut Vec<u8>, len: usize) {
    const NAME: &[u8] = b"vet-pad";
    fn leb(mut n: u64) -> Vec<u8> {
        let mut out = Vec::new();
        loop {
            let mut byte = (n & 0x7f) as u8;
            n >>= 7;
            if n != 0 {
                byte |= 0x80;
            }
            out.push(byte);
            if n == 0 {
                return out;
            }
        }
    }
    let name = leb(NAME.len() as u64);
    for size_len in 1..=5 {
        // The size covers the name's length, the name and the zeros:
        // the section content whole, not the zeros alone.
        let Some(content) = len.checked_sub(b.len() + 1 + size_len) else {
            continue;
        };
        if content < name.len() + NAME.len() {
            continue;
        }
        if leb(content as u64).len() != size_len {
            continue;
        }
        b.push(0);
        b.extend(leb(content as u64));
        b.extend(name.clone());
        b.resize(len, 0);
        return;
    }
    unreachable!("no custom section reaches {len}");
}

/// The probe padded past the 8 MiB of a core module by a component
/// custom section: the size a componentize-js hook stands at, held as
/// bytes here and never committed as a large file.
fn enlarged_probe() -> Vec<u8> {
    let mut b = component();
    pad(&mut b, (8 << 20) + 4096);
    assert!(b.len() > (8 << 20));
    b
}

/// A gate hook's component the size a componentize-js build stands at is
/// kept by vetting: the one module the door compiles is held to the
/// door's component cap, not to the 8 MiB of a core module. The core
/// module beside it is kept as itself.
#[test]
fn a_gate_hook_component_past_a_module_s_cap_is_kept_by_vetting() {
    let d = tehas_core::testdir::TestDir::new("operator-vet-gate-component-large");
    let entry = "dist/wasm/gate.wasm";
    gated_plugin(&d, entry, &enlarged_probe(), &module(&ALLOWED, true));
    let out = operator(&["vet", &d.to_string_lossy()]);
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "stdout {text} stderr {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let (ok, whys, sha) = audited(&text, entry);
    assert!(ok, "the door's cap, not a module's, holds it: {whys:?}");
    assert_eq!(sha, tehas_core::sum::sha256_hex(&enlarged_probe()));
    assert!(audited(&text, "dist/wasm/score.wasm").0);
}

/// The same large component listed where the gate runs no component is
/// an ordinary module, refused at 8 MiB: the door's cap belongs to the
/// one entry the gate asks, and to nothing else.
#[test]
fn a_large_component_listed_off_the_gate_entry_is_refused_at_a_module_s_cap() {
    let d = tehas_core::testdir::TestDir::new("operator-vet-large-listed");
    std::fs::create_dir_all(d.join("dist/hook")).unwrap();
    std::fs::write(
        d.join("dist/hook/before.js"),
        "export function run(c) { return c; }\n",
    )
    .unwrap();
    gated_plugin(
        &d,
        "dist/wasm/gate.wasm",
        &enlarged_probe(),
        &module(&ALLOWED, true),
    );
    std::fs::write(
        d.join("tehas-plugin.json"),
        serde_json::json!({
            "plugin": 2, "spec": "2.0.0-r8", "name": "demo", "label": "Demo",
            "asks": ["product", GATE], "timeout": 60, "driver": "dist/driver/main.js",
            "hooks": [{"at": GATE, "entry": "dist/hook/before.js"}],
            "wasm": {"gate": {"path": "dist/wasm/gate.wasm"},
                     "score": {"path": "dist/wasm/score.wasm"}},
        })
        .to_string(),
    )
    .unwrap();
    let out = operator(&["vet", &d.to_string_lossy()]);
    assert_eq!(out.status.code(), Some(1));
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(
        audited(&text, "dist/wasm/gate.wasm").1,
        ["over 8388608 bytes"],
        "the module's cap holds a module, by path and manifest"
    );
    assert!(audited(&text, "dist/wasm/score.wasm").0);
}

/// A core module past its cap under `dist/wasm/` stays refused, with a
/// gate hook standing at its entry beside it: the gate's cap is one
/// path's, not the area's.
#[test]
fn a_core_module_past_its_cap_under_dist_wasm_is_still_refused() {
    let d = tehas_core::testdir::TestDir::new("operator-vet-large-core");
    let entry = "dist/wasm/gate.wasm";
    let mut big = module(&ALLOWED, true);
    pad(&mut big, (8 << 20) + 4096);
    gated_plugin(&d, entry, &component(), &big);
    let out = operator(&["vet", &d.to_string_lossy()]);
    assert_eq!(out.status.code(), Some(1));
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(
        audited(&text, "dist/wasm/score.wasm").1,
        ["over 8388608 bytes"]
    );
    assert!(audited(&text, entry).0, "the entry's own component is kept");
}

/// The adapter's vetting is unchanged by the gate's component: the
/// adapter's one component is still kept as the component of part 10.1,
/// and the modules its `wasm` list holds are still audited as core
/// modules.
#[test]
fn an_adapters_vetting_keeps_its_component_and_its_core_modules() {
    let d = tehas_core::testdir::TestDir::new("operator-vet-adapter");
    std::fs::write(
        d.join("tehas-plugin.json"),
        serde_json::json!({
            "plugin": 2, "spec": "2.0.0-r8", "name": "demo", "label": "Demo",
            "kind": "adapter", "runtime": "component",
            "asks": ["http", "files"],
            "origins": {"api": {"url": "https://api.example.com", "credential": true,
                                "methods": ["GET"], "body": "bounded(2048)"}},
            "adapter": {"world": tehas_core::plugin::manifest::adapter_world("2.0.0"),
                        "component": "dist/wasm/adapter.wasm",
                        "realms": ["code-host"], "ports": ["status"],
                        "credential": "github"},
            "wasm": {"score": {"path": "dist/wasm/score.wasm"}},
        })
        .to_string(),
    )
    .unwrap();
    std::fs::create_dir_all(d.join("dist/wasm")).unwrap();
    std::fs::write(d.join("dist/wasm/adapter.wasm"), component()).unwrap();
    std::fs::write(d.join("dist/wasm/score.wasm"), module(&ALLOWED, true)).unwrap();
    let out = operator(&["vet", &d.to_string_lossy()]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(audited(&text, "dist/wasm/adapter.wasm").0);
    assert!(audited(&text, "dist/wasm/score.wasm").0);
}

/// The manifest of a plugin with one driver, one JavaScript file and one
/// module, which the program's `vet` reads from its folder.
fn manifest() -> String {
    r#"{"plugin": 2, "spec": "2.0.0-r8", "name": "demo", "label": "Demo",
        "asks": [], "timeout": 60, "driver": "dist/driver/main.js",
        "wasm": {"score": {"path": "dist/wasm/score.wasm"}}}"#
        .to_string()
}

/// The folder of the plugin above: the driver's text, and the module's
/// bytes.
fn plugin(d: &Path, wasm: &[u8]) {
    std::fs::write(d.join("tehas-plugin.json"), manifest()).unwrap();
    std::fs::create_dir_all(d.join("dist/driver")).unwrap();
    std::fs::create_dir_all(d.join("dist/wasm")).unwrap();
    std::fs::write(
        d.join("dist/driver/main.js"),
        "export function run(c) { return c; }\n",
    )
    .unwrap();
    std::fs::write(d.join("dist/wasm/score.wasm"), wasm).unwrap();
}

/// `vet` of a kept plugin: one object, api 1, the engine named absent (no
/// build of this tehas holds one yet, and the answer says so instead of
/// pretending), and the module kept by the audit. Exit 0.
#[test]
fn the_answer_is_one_object_the_engine_named_and_the_module_kept() {
    let d = tehas_core::testdir::TestDir::new("operator-vet-ok");
    plugin(&d, &module(&ALLOWED, true));
    let out = operator(&["vet", &d.to_string_lossy()]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(text.lines().count(), 1, "{text}");
    let j: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(j["api"], 1);
    assert_eq!(j["parsed"], serde_json::json!([]), "no engine answers");
    assert!(
        j["engine"]["absent"]
            .as_str()
            .is_some_and(|w| w.contains("no engine")),
        "{j}"
    );
    assert_eq!(j["audited"][0]["file"], "dist/wasm/score.wasm");
    assert_eq!(j["audited"][0]["ok"], true);
    assert_eq!(
        j["audited"][0]["sha256"],
        tehas_core::sum::sha256_hex(&module(&ALLOWED, true))
    );
    assert_eq!(j["audited"][0]["whys"], serde_json::json!([]));
}

/// The law of the audit at the program: a stripped module is an entry not
/// kept, its why named, and the exit refused. Drop the audit and this
/// goes red: the entry would be kept and the exit 0.
#[test]
fn a_stripped_module_is_answered_refused_with_its_why() {
    let d = tehas_core::testdir::TestDir::new("operator-vet-stripped");
    plugin(&d, &module(&ALLOWED, false));
    let out = operator(&["vet", &d.to_string_lossy()]);
    assert_eq!(out.status.code(), Some(1));
    let j: Value = serde_json::from_str(&String::from_utf8(out.stdout).unwrap()).unwrap();
    assert_eq!(j["audited"][0]["ok"], false);
    assert_eq!(
        j["audited"][0]["whys"][0],
        "has no name section: a stripped module is refused"
    );
}

/// A module the manifest lists that the folder does not hold is an entry
/// not kept, naming what it cannot be: dist vetting refuses it too, and
/// the audit says it as well, so neither command can miss it.
#[test]
fn a_module_the_folder_does_not_hold_is_answered_refused() {
    let d = tehas_core::testdir::TestDir::new("operator-vet-missing");
    plugin(&d, &module(&ALLOWED, true));
    std::fs::remove_file(d.join("dist/wasm/score.wasm")).unwrap();
    let out = operator(&["vet", &d.to_string_lossy()]);
    assert_eq!(out.status.code(), Some(1));
    let j: Value = serde_json::from_str(&String::from_utf8(out.stdout).unwrap()).unwrap();
    assert_eq!(j["audited"][0]["ok"], false);
    assert!(
        j["audited"][0]["whys"][0]
            .as_str()
            .is_some_and(|w| w.contains("cannot be read")),
        "{j}"
    );
}

/// The usage of the mode: a folder always named, and none of it reaches
/// standard output.
#[test]
fn the_usage_names_no_person_command_and_a_folder_is_always_given() {
    for args in [
        &["vet"][..],
        &["vet", ""],
        &["vet", "p", "more"],
        &["vet", "p", "--quiet"],
    ] {
        let out = operator(args);
        assert_eq!(out.status.code(), Some(64), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
    }
    // A folder without a manifest that reads is the mode's 78.
    let d = tehas_core::testdir::TestDir::new("operator-vet-none");
    let out = operator(&["vet", &d.to_string_lossy()]);
    assert_eq!(out.status.code(), Some(78));
    assert!(out.stdout.is_empty());
}
