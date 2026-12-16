//! The module engine of part 1.1: the one owner of part 1.1's audit of a
//! module's bytes. Vetting answers with it (`crate::vet`), and the rows
//! of `wasm.load` and `run.module` hold every module to it before one
//! compiles: one audit, with one owner.

use wasmparser::{Parser, Payload, TypeRef, Validator, WasmFeatures};

/// The null WASI preview 1 of part 1.1: no preopened directories and no
/// sockets, output to 1 and 2 logged, random and a monotonic clock from
/// the operator, and an exit that traps.
const WASI: &str = "wasi_snapshot_preview1";
const WASI_CALLS: [&str; 4] = ["fd_write", "random_get", "clock_time_get", "proc_exit"];

/// The features part 1.1 allows: wasmtime's defaults, the proposals
/// common toolchains emit for pure compute. Threads, shared memory and
/// memory64 are refused.
fn features() -> WasmFeatures {
    WasmFeatures::default()
        - WasmFeatures::THREADS
        - WasmFeatures::SHARED_EVERYTHING_THREADS
        - WasmFeatures::MEMORY64
}

/// Part 1.1's audit of one module's bytes: its header, what it validates
/// to, its imports against the list of part 1.1, its features (shared
/// memory and memory64 are refused) and its name section (a stripped
/// module is refused). `component` is true for an adapter's one component,
/// which part 10.1 shapes: the audit holds it to validating. Each rule it
/// breaks, named; empty when the module is kept. The audit is what vetting
/// answers with (`crate::vet`) and what these rows hold every module to
/// before one compiles: the one audit, with one owner.
pub fn audit(bytes: &[u8], component: bool) -> Vec<String> {
    const COMPONENT: &[u8] = b"\0asm\x0d\0\x01\0";
    const MODULE: &[u8] = b"\0asm\x01\0\0\0";
    if bytes.len() < 8 {
        return vec!["not a WebAssembly module: too short for a header".to_string()];
    }
    let is_component = &bytes[..8] == COMPONENT;
    let is_module = &bytes[..8] == MODULE;
    if !is_component && !is_module {
        return vec!["not a WebAssembly module: no header wasmtime reads".to_string()];
    }
    if is_component && !component {
        return vec!["a component, which only an adapter's one module may be".to_string()];
    }
    if !is_component && component {
        return vec!["a core module where the adapter's component stands".to_string()];
    }
    if let Err(why) = Validator::new_with_features(features()).validate_all(bytes) {
        return vec![format!("does not validate: {why}")];
    }
    if is_component {
        return Vec::new();
    }
    let mut out: Vec<String> = Vec::new();
    let mut named = false;
    for payload in Parser::new(0).parse_all(bytes) {
        match payload.expect("validated above") {
            Payload::ImportSection(s) => {
                for group in s {
                    let group = group.expect("validated above");
                    for one in group {
                        let (_, i) = one.expect("validated above");
                        let held = (i.module == "env" && i.name == "abort")
                            || (i.module == WASI && WASI_CALLS.contains(&i.name));
                        if !held {
                            out.push(format!(
                                "imports {}.{}, which part 1.1 does not allow",
                                i.module, i.name
                            ));
                        }
                        if let TypeRef::Memory(m) = i.ty {
                            if m.shared {
                                out.push(
                                    "imports shared memory, which part 1.1 refuses".to_string(),
                                );
                            }
                            if m.memory64 {
                                out.push(
                                    "imports a 64-bit memory, which part 1.1 refuses".to_string(),
                                );
                            }
                        }
                    }
                }
            }
            Payload::MemorySection(s) => {
                for m in s.into_iter().flatten() {
                    if m.shared {
                        out.push("holds shared memory, which part 1.1 refuses".to_string());
                    }
                    if m.memory64 {
                        out.push("holds a 64-bit memory, which part 1.1 refuses".to_string());
                    }
                }
            }
            Payload::CustomSection(c) if c.name() == "name" => {
                named = true;
            }
            _ => {}
        }
    }
    if !named {
        out.push("has no name section: a stripped module is refused".to_string());
    }
    out
}
