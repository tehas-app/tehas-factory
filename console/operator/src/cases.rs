//! The runner of a plugin's tests (`tehas plugin test`): each test is a
//! component of the world `plugin-test` (`api/wit/test.wit`), run once in
//! a fresh store and instance under the run's limits, linked to the fakes
//! of `tehas_plugin_api::fake` through the same `Host` that holds a real
//! run to its grants. A case starts from the manifest's grants. The cases
//! come back by name, each with why it failed or none.
//!
//! A test built from JavaScript reaches this runner through the engine,
//! once the engine is in the operator: it is a component of the same
//! world, so it is run here and not by a runner of its own.

use std::fs;
use std::path::Path;
use std::time::Duration;

use tehas_core::plugin::build::MANIFEST;
use tehas_core::plugin::{grant, manifest};
use tehas_plugin_api::fake::{self, Asks, Fake};
use tehas_plugin_api::grant::{Grant, Live, Name};
use tehas_plugin_api::host::Host;
use wasmtime::component::{Component, Linker};

use crate::imports::{interface, Imports};
use crate::limits::Limits;
use crate::run::{Operator, Run};

pub use tehas_plugin_api::fake::Case;

/// Where a plugin's built tests are, in its folder.
pub const TESTS: &str = "dist/test";

/// The most bytes of one test component: a file of `dist/` at most.
const TEST_MAX: u64 = 8 << 20;

/// A run's time when the manifest names none.
const TIMEOUT: Duration = Duration::from_secs(60);

/// The live names a `live:` ask may give, as the plugin api types them.
const LIVE: [Live; 4] = [Live::Status, Live::Running, Live::Analytics, Live::Plugins];

/// The grant one ask gives a run: what core's list of asks lets through,
/// read into the grant a run is held to. An ask that gives a run nothing
/// to reach (a view, a hook, a schedule, ...) gives none.
pub fn ask(word: &str) -> Result<Option<Grant>, String> {
    grant::check(word)?;
    let name = |v: &str| Name::parse(v).map_err(|e| format!("{e:?}"));
    Ok(match word.split_once(':') {
        None => match word {
            "product" => Some(Grant::Product),
            "history" => Some(Grant::History),
            "keep" => Some(Grant::Keep),
            "files" => Some(Grant::Files { issues: 1 }),
            _ => None,
        },
        // A token budget, `model:<tokens>`, digits only; core keeps its own
        // test to itself, and check above has read the word already.
        Some(("model", tokens))
            if !tokens.is_empty() && tokens.bytes().all(|b| b.is_ascii_digit()) =>
        {
            Some(Grant::Model {
                tokens: tokens.parse().map_err(|_| format!("{word}: past a u32"))?,
            })
        }
        Some(("feed", feed)) => Some(Grant::Feed(name(feed)?)),
        Some(("live", live)) => LIVE.into_iter().find(|l| l.word() == live).map(Grant::Live),
        Some(_) => None,
    })
}

/// The asks of a manifest: its own words and the modules it lists, read
/// by [`ask`].
pub fn asks(words: &[String], modules: &[String]) -> Result<Asks, String> {
    let modules = modules
        .iter()
        .map(|m| Name::parse(m).map_err(|e| format!("module {m}: {e:?}")))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Asks::new(ask, words.to_vec(), modules))
}

/// Runs the cases of one test component whose names contain `filter`, or
/// all of them, under `limits`. The error says why the test did not run:
/// a component that does not link, a trap, a limit, or the manifest's
/// grants refused.
pub fn run(
    operator: &Operator,
    component: &Component,
    asks: &Asks,
    filter: Option<&str>,
    limits: Limits,
) -> Result<Vec<Case>, String> {
    let host = Host::for_tests(asks.clone()).map_err(|e| format!("the grants: {e:?}"))?;
    let mut linker: Linker<Run<Host<Fake>>> = Linker::new(operator.engine());
    fake::add_to_linker(&mut linker, Run::data_mut)
        .map_err(|e| format!("the test world does not link: {e}"))?;
    let imports = Imports::from_linker(linker);
    let tests = interface("tests").expect("the world names its package");
    operator
        .run(component, &imports, limits, host, |exports| {
            exports
                .call_in::<(Option<&str>,), (Vec<Case>,)>(&tests, "run", (filter,))
                .map(|(cases,)| cases)
        })
        .map_err(|ended| ended.to_string())
}

/// One test component of a plugin's folder and what came of it: its
/// cases, or why it did not run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ran {
    /// Its path in the folder, as `dist/test/<name>.wasm`.
    pub file: String,
    pub cases: Vec<Case>,
    pub failure: Option<String>,
}

/// Runs every test of the plugin in `dir`: each `dist/test/*.wasm`, in the
/// order of their names, once, under the manifest's grants and timeout.
/// The error says why nothing ran: no manifest that reads, or no test. A
/// file is read only when it is a regular file reached through no link.
pub fn folder(dir: &Path, filter: Option<&str>) -> Result<Vec<Ran>, String> {
    let shown = dir.display();
    let bytes = regular(&dir.join(MANIFEST), manifest::BYTES_MAX as u64)
        .map_err(|why| format!("{shown}/{MANIFEST}: {why}"))?;
    let name = serde_json::from_slice::<serde_json::Value>(&bytes)
        .ok()
        .and_then(|v| v.get("name")?.as_str().map(str::to_string))
        .unwrap_or_default();
    let m = manifest::read(&bytes, &name)
        .map_err(|why| format!("{shown}/{MANIFEST}: {}", why.join("; ")))?;
    let modules: Vec<String> = m.wasm.iter().map(|w| w.name.clone()).collect();
    let asks = asks(&m.asks, &modules)?;
    let limits = Limits::for_timeout(m.timeout.map_or(TIMEOUT, Duration::from_secs));
    let tests = dir.join(TESTS);
    if fs::symlink_metadata(&tests).map_or(true, |t| !t.is_dir()) {
        return Err(format!("{shown} has no folder {TESTS}"));
    }
    let mut files: Vec<String> = fs::read_dir(&tests)
        .map_err(|e| format!("{shown}/{TESTS}: {e}"))?
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|f| f.ends_with(".wasm"))
        .collect();
    files.sort();
    if files.is_empty() {
        return Err(format!("{shown}/{TESTS} holds no test, a .wasm file"));
    }
    let operator = Operator::new(1).map_err(|e| format!("no operator: {e}"))?;
    Ok(files
        .into_iter()
        .map(|f| {
            let file = format!("{TESTS}/{f}");
            let ran = regular(&tests.join(&f), TEST_MAX)
                .and_then(|bytes| {
                    Component::new(operator.engine(), bytes)
                        .map_err(|e| format!("not a component: {e}"))
                })
                .and_then(|c| run(&operator, &c, &asks, filter, limits));
            match ran {
                Ok(cases) => Ran {
                    file,
                    cases,
                    failure: None,
                },
                Err(why) => Ran {
                    file,
                    cases: Vec::new(),
                    failure: Some(why),
                },
            }
        })
        .collect())
}

/// The bytes of a regular file reached through no link, of at most `max`.
fn regular(path: &Path, max: u64) -> Result<Vec<u8>, String> {
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("not a regular file".into());
    }
    if meta.len() > max {
        return Err(format!("over {max} bytes"));
    }
    fs::read(path).map_err(|e| e.to_string())
}
