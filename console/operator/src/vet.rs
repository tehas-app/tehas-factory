//! The vetting the operator answers for `tehas plugin check` and `tehas
//! plugin review` (plugin spec 2.0.0, part 3; the floating file's part 9
//! item 3): what the engine makes of each JavaScript file of `dist/`, and
//! part 1.1's audit of each WebAssembly module, its imports, its features
//! and its name section. The program's `vet` (src/main.rs) runs it for
//! those commands, the way `test` runs for `tehas plugin test`, so the
//! console links no wasmtime or engine of its own. It reads the plugin's
//! folder as `test` reads it: regular files reached through no link, each
//! file at most its area's cap, the gate's one component at the door's
//! component cap.
//!
//! The answer, api 1: `engine` names why no engine answered, `parsed`
//! holds one entry for each JavaScript file of `dist/` and `audited` one
//! for each module the manifest lists, each with the sha256 of the bytes
//! the operator read, so the commands can hold them to the bytes they
//! vetted. The audit answers as a component for the one module the gate
//! runs as one: the listed module whose path is the entry of the hook at
//! the gate's point ([`tehas_core::plugin::manifest::gate_component`]);
//! every other listed module is audited as a core module. A file the
//! engine refused, or a module that breaks part 1.1, is an entry with
//! `ok` false and its whys named.

use std::fs;
use std::path::Path;

use serde_json::{json, Value};
use tehas_core::plugin::fetch::MANIFEST;
use tehas_core::plugin::{dist, manifest};
use tehas_core::sum::sha256_hex;

/// Part 1.1's audit of one module's bytes, owned by the module engine
/// (`crate::module`), which holds every module it loads to it too. The
/// commands and vetting answer with it; the laws are in `tests/vet_laws`.
pub use crate::module::audit;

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
/// What was made of one JavaScript file.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Parsed {
    /// There is no engine to read it with, named by why.
    Absent(&'static str),
}

/// Why the operator holds no engine: the component of part 1 is built by
/// the release workflow and pinned by digest in `api/engine/pin`, which
/// the operator does not read yet.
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
        let parsed = if self.engine.is_some() {
            Vec::new()
        } else {
            self.parsed.iter().map(fact).collect::<Vec<_>>()
        };
        let audited = self.audited.iter().map(fact).collect::<Vec<_>>();
        let failed = parsed
            .iter()
            .chain(&audited)
            .filter(|f| !f["ok"].as_bool().unwrap())
            .count();
        let mut value = json!({
            "api": 1,
            "parsed": parsed,
            "audited": audited,
        });
        if let Some(why) = &self.engine {
            value["engine"] = json!({"absent": why});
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
        // The gate's hook entry is the one listed module that stands as
        // a component: the module whose path the hook at the point names
        // by its entry, which the gate carries to the door as the ask's
        // component. The one question is core's to answer, so vetting and
        // the gate never disagree about which module is which kind.
        let gate = manifest::gate_component(&m);
        listed = m
            .wasm
            .iter()
            .chain(m.view_wasm.iter())
            .map(|w| (w.path.clone(), gate == Some(w.path.as_str())))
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
        // The engine is not in the operator yet, so this is the only
        // answer there is: the parse is left unchecked by name, on the
        // first file, as `folder` answers with no parsed list.
        let Parsed::Absent(why) = parse(text, s.library);
        engine = Some(why.to_string());
        break;
    }
    // Part 1.1 audits every module the manifest lists, each as the kind
    // its place names: the gate's component at the hook's entry, a core
    // module everywhere else.
    let audited = listed
        .into_iter()
        .map(
            |(path, component)| match regular(&dir.join(&path), dist::read_max_of(&m, &path)) {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn fact(file: &str, ok: bool) -> Fact {
        Fact {
            file: file.to_string(),
            sha256: sha256_hex(&[]),
            ok,
            whys: if ok {
                Vec::new()
            } else {
                vec!["refused".to_string()]
            },
        }
    }

    /// The count belongs to the answer written, not to entries hidden by
    /// the engine's absence.
    #[test]
    fn json_counts_only_the_entries_it_writes() {
        let answer = Answer {
            engine: Some(ABSENT.to_string()),
            parsed: vec![fact("dist/driver/a.js", false)],
            audited: vec![
                fact("dist/wasm/bad.wasm", false),
                fact("dist/wasm/good.wasm", true),
            ],
        };
        let (text, failed) = answer.json();
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["parsed"], json!([]));
        let refused = value["audited"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|entry| !entry["ok"].as_bool().unwrap())
            .count();
        assert_eq!(failed, refused);
        assert_eq!(failed, 1);
    }

    fn non_utf8_answer(dir: &str, bad: &str) -> (String, usize) {
        let d = tehas_core::testdir::TestDir::new(dir);
        std::fs::write(
            d.join("tehas-plugin.json"),
            r#"{"plugin":2,"spec":"2.0.0-r8","name":"demo","label":"Demo","asks":[],"timeout":60,"driver":"dist/driver/main.js"}"#,
        )
        .unwrap();
        std::fs::create_dir_all(d.join("dist/driver")).unwrap();
        std::fs::write(
            d.join("dist/driver/main.js"),
            "export function run(c) { return c; }\n",
        )
        .unwrap();
        std::fs::write(d.join(format!("dist/driver/{bad}.js")), [0xff, 0xfe]).unwrap();
        folder(&d).unwrap().json()
    }

    /// A bad file on either side of the first readable file gives the
    /// same answer and the same exit count.
    #[test]
    fn non_utf8_file_order_does_not_change_the_answer() {
        let before = non_utf8_answer("operator-vet-non-utf8-before", "a");
        let after = non_utf8_answer("operator-vet-non-utf8-after", "z");
        assert_eq!(before, after);
        assert_eq!(before.1, 0, "{before:?}");
        let value: Value = serde_json::from_str(&before.0).unwrap();
        assert_eq!(value["parsed"], json!([]));
    }
}
