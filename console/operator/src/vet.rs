//! The vetting the operator answers for `tehas plugin check` and `tehas
//! plugin review` (plugin spec 2.0.0, part 3; the floating file's part 9
//! item 3): what the engine makes of each JavaScript file of `dist/`, and
//! part 1.1's audit of each WebAssembly module, its imports, its features
//! and its name section. The program's `vet` (src/main.rs) runs it for
//! those commands, the way `test` runs for `tehas plugin test`, so the
//! console links no wasmtime or engine of its own. It reads the plugin's
//! folder as `test` reads it: regular files reached through no link, each
//! file at most its area's cap.
//!
//! The answer, api 1: `engine` names why no engine answered, `parsed`
//! holds one entry for each JavaScript file of `dist/` and `audited` one
//! for each module the manifest lists, each with the sha256 of the bytes
//! the operator read, so the commands can hold them to the bytes they
//! vetted. A file the engine refused, or a module that breaks part 1.1,
//! is an entry with `ok` false and its whys named.

use std::fs;
use std::path::Path;

use serde_json::{json, Value};
use tehas_core::plugin::fetch::MANIFEST;
use tehas_core::plugin::{dist, manifest};
use tehas_core::sum::sha256_hex;
use wasmparser::{Parser, Payload, TypeRef, Validator, WasmFeatures};

/// The engine: StarlingMonkey through componentize-js in `--script-only`
/// mode (part 1, decision 27), the one component every driver and view's
/// JavaScript is loaded into as text. Vetting asks it to parse each
/// JavaScript file of a `dist/` (part 3, "Parse"), which is an authority
/// no hand-written reader is: what the engine parses is what would run.
/// The release builds the component once for each componentize-js release
/// and names it by digest (part 1). Until that lands in the operator the
/// engine is absent, and a parse says so by name: vetting reports each
/// such file as not checked, never as kept.
///
/// What the engine made of one JavaScript file: it parsed as a module, it
/// did not, or the operator holds no engine to read it with.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Parsed {
    // The two answers of an engine that is there. The seam is built
    // ahead of the release workflow that builds the component, so until
    // that lands only Absent is ever said.
    #[allow(dead_code)]
    Ok,
    #[allow(dead_code)]
    No(String),
    /// There is no engine to read it with, named by why.
    Absent(&'static str),
}

/// Why the operator holds no engine: the component of part 1 is built by
/// the release workflow and pinned by digest, which is a gate file still
/// to be built.
const ABSENT: &str =
    "the operator holds no engine yet: the engine component of part 1 is not built into it";

/// Parse `text`, one JavaScript file of a `dist/`, as a module. `library`
/// is true for a file of a listed vendor library, which may be a classic
/// script where the plugin's own code is always a module.
fn parse(_text: &str, _library: bool) -> Parsed {
    Parsed::Absent(ABSENT)
}

/// A file the operator read, and what came of reading it.
#[derive(Debug, PartialEq, Eq)]
struct Fact {
    /// Its path in the folder, as `dist/...`.
    file: String,
    /// The sha256 of the bytes the operator read.
    sha256: String,
    ok: bool,
    /// Each rule it breaks, named; empty when `ok`.
    whys: Vec<String>,
}

/// A file of `dist/` read for the engine: its path, its bytes, true for a
/// file of a listed vendor library (which may be a classic script where
/// the plugin's own code is a module), and the why when it could not be
/// read at all.
struct Source {
    file: String,
    bytes: Vec<u8>,
    library: bool,
    why: Option<String>,
}

/// What the operator made of a plugin's `dist/`.
#[derive(Debug, PartialEq, Eq)]
pub struct Answer {
    /// None when an engine parsed every JavaScript file, Some with the
    /// why when the operator holds none.
    engine: Option<String>,
    parsed: Vec<Fact>,
    audited: Vec<Fact>,
}

impl Answer {
    /// The answer's JSON text, and how many entries were not kept.
    pub fn json(&self) -> (String, usize) {
        let fact = |f: &Fact| {
            json!({
                "file": f.file,
                "sha256": f.sha256,
                "ok": f.ok,
                "whys": f.whys,
            })
        };
        let failed = self
            .parsed
            .iter()
            .chain(&self.audited)
            .filter(|f| !f.ok)
            .count();
        let mut value = json!({
            "api": 1,
            "parsed": self.parsed.iter().map(fact).collect::<Vec<_>>(),
            "audited": self.audited.iter().map(fact).collect::<Vec<_>>(),
        });
        if let Some(why) = &self.engine {
            value["engine"] = json!({"absent": why});
            value["parsed"] = json!([]);
        }
        (value.to_string(), failed)
    }
}

/// The vetting of the plugin in `dir`: every JavaScript file of `dist/`
/// through the engine, and every module the manifest lists through the
/// audit of part 1.1. The error says why nothing answered: no manifest
/// that reads.
pub fn folder(dir: &Path) -> Result<Answer, String> {
    let shown = dir.display();
    let bytes = regular(&dir.join(MANIFEST), manifest::BYTES_MAX as u64)
        .map_err(|why| format!("{shown}/{MANIFEST}: {why}"))?;
    let name = serde_json::from_slice::<Value>(&bytes)
        .ok()
        .and_then(|v| v.get("name")?.as_str().map(str::to_string))
        .unwrap_or_default();
    let m = manifest::read(&bytes, &name)
        .map_err(|why| format!("{shown}/{MANIFEST}: {}", why.join("; ")))?;
    // The files of dist/, and the modules the manifest lists.
    let mut sources: Vec<Source> = Vec::new();
    let mut listed: Vec<(String, bool)> = Vec::new();
    let dist_dir = dir.join("dist");
    if dist_dir.is_dir() {
        let mut paths = Vec::new();
        walk(&dist_dir, dist::DIST, &mut paths)
            .map_err(|e| format!("{shown}/dist/: could not be listed: {e}"))?;
        let vendor: Vec<String> = m
            .vendor
            .iter()
            .flat_map(|v| {
                v.files
                    .iter()
                    .map(move |(f, _)| format!("dist/vendor/{}/{}", v.name, f))
            })
            .collect();
        for path in paths {
            if !(path.ends_with(".js") || path.ends_with(".mjs")) || !plain(&path) {
                continue;
            }
            sources.push(match regular(&dir.join(&path), dist::read_max(&path)) {
                Ok(bytes) => Source {
                    why: None,
                    library: vendor.contains(&path),
                    file: path,
                    bytes,
                },
                Err(why) => Source {
                    why: Some(why),
                    library: false,
                    file: path,
                    bytes: Vec::new(),
                },
            });
        }
        listed = m
            .wasm
            .iter()
            .chain(m.view_wasm.iter())
            .map(|w| (w.path.clone(), false))
            .chain(m.adapter.iter().map(|a| (a.component.clone(), true)))
            .collect();
    }
    // The engine parses every JavaScript file of dist/, or names why it
    // cannot: one answer for all of them.
    let mut engine: Option<String> = None;
    let mut parsed = Vec::new();
    for s in &sources {
        if let Some(why) = &s.why {
            parsed.push(Fact {
                file: s.file.clone(),
                sha256: sha256_hex(&s.bytes),
                ok: false,
                whys: vec![why.clone()],
            });
            continue;
        }
        let text = match std::str::from_utf8(&s.bytes) {
            Ok(t) => t,
            Err(_) => {
                parsed.push(Fact {
                    file: s.file.clone(),
                    sha256: sha256_hex(&s.bytes),
                    ok: false,
                    whys: vec!["not UTF-8 text".to_string()],
                });
                continue;
            }
        };
        match parse(text, s.library) {
            Parsed::Ok => parsed.push(Fact {
                file: s.file.clone(),
                sha256: sha256_hex(&s.bytes),
                ok: true,
                whys: Vec::new(),
            }),
            Parsed::No(why) => parsed.push(Fact {
                file: s.file.clone(),
                sha256: sha256_hex(&s.bytes),
                ok: false,
                whys: vec![why],
            }),
            Parsed::Absent(why) => {
                engine = Some(why.to_string());
                break;
            }
        }
    }
    // Part 1.1 audits every module the manifest lists.
    let audited = listed
        .into_iter()
        .map(
            |(path, component)| match regular(&dir.join(&path), dist::read_max(&path)) {
                Ok(bytes) => {
                    let whys = audit(&bytes, component);
                    Fact {
                        sha256: sha256_hex(&bytes),
                        ok: whys.is_empty(),
                        file: path,
                        whys,
                    }
                }
                Err(why) => Fact {
                    file: path,
                    sha256: sha256_hex(&[]),
                    ok: false,
                    whys: vec![why],
                },
            },
        )
        .collect();
    Ok(Answer {
        engine,
        parsed,
        audited,
    })
}

/// Whether `path` is a name vetting can hold to: what `plain_name` in
/// core's dist vetting names, kept here as the operator's own bound on
/// what it walks. A file of another name is refused by vetting anyway;
/// the operator reads none of it.
fn plain(path: &str) -> bool {
    path.bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"._-/".contains(&b))
        && path.split('/').all(|p| !matches!(p, "" | "." | ".."))
}

/// The bytes of a regular file reached through no link, of at most `max`.
fn regular(path: &Path, max: u64) -> Result<Vec<u8>, String> {
    let meta = fs::symlink_metadata(path).map_err(|e| format!("cannot be read: {e}"))?;
    if !meta.is_file() {
        return Err("not a regular file".to_string());
    }
    if meta.len() > max {
        return Err(format!("over {max} bytes"));
    }
    fs::read(path).map_err(|e| format!("cannot be read: {e}"))
}

/// The files under `at` of `dir`, by their path in the folder. A link is
/// followed by nothing: neither a linked file nor a linked folder.
fn walk(dir: &Path, at: &str, out: &mut Vec<String>) -> std::io::Result<()> {
    let mut entries: Vec<_> = fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().into_owned();
        let path = format!("{at}{name}");
        let kind = e.file_type()?;
        if kind.is_dir() {
            walk(&e.path(), &format!("{path}/"), out)?;
        } else if kind.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

/// The features part 1.1 allows: wasmtime's defaults, the proposals
/// common toolchains emit for pure compute. Threads, shared memory and
/// memory64 are refused.
fn features() -> WasmFeatures {
    WasmFeatures::default()
        - WasmFeatures::THREADS
        - WasmFeatures::SHARED_EVERYTHING_THREADS
        - WasmFeatures::MEMORY64
}

/// The null WASI preview 1 of part 1.1: no preopened directories and no
/// sockets, output to 1 and 2 logged, random and a monotonic clock from
/// the operator, and an exit that traps.
const WASI: &str = "wasi_snapshot_preview1";
const WASI_CALLS: [&str; 4] = ["fd_write", "random_get", "clock_time_get", "proc_exit"];

/// Part 1.1's audit of one module's bytes: its header, what it validates
/// to, its imports against the list of part 1.1, its features (shared
/// memory and memory64 are refused) and its name section (a stripped
/// module is refused). `component` is true for an adapter's one component,
/// which part 10.1 shapes: the audit holds it to validating. Each rule it
/// breaks, named; empty when the module is kept.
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
