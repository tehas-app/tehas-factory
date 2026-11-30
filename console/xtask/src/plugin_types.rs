//! plugin-types: `api/tehas.d.ts`, the types a plugin's driver is written
//! against, from the `tehas:plugin` world in `api/wit`, and
//! `api/tehas-test.d.ts`, what its tests add from the `plugin-test` world.
//! The declarations are what `jco guest-types` writes, with jco's defaults
//! (js-component-bindgen in guest mode, pinned in ../Cargo.toml), put in one
//! file each: a module to import first, then jco's world file without its
//! references, then its interface files by name. The test file leaves out
//! what `tehas.d.ts` declares, so a test is checked with both.
//!
//! `tehas` is the name a driver imports (operator spec, floating part 2):
//! one namespace for each interface the world imports, re-exported from its
//! `tehas:plugin/<interface>@<version>` module. `tehas-test` is the prelude
//! a test imports, `api/tehas-test.js`.

use std::path::Path;

use js_component_bindgen::{TranspileConfig, TranspileOpts, TypeGenerationConfig};
use wit_parser::{Resolve, WorldId, WorldItem, WorldKey};

/// The WIT, relative to the repository.
const WIT: &str = "api/wit";

/// The files written, relative to the repository.
const OUT: &str = "api/tehas.d.ts";
const TEST_OUT: &str = "api/tehas-test.d.ts";

/// The prelude whose types `TEST_OUT` declares.
#[cfg(test)]
const PRELUDE: &str = "api/tehas-test.js";

/// The world a plugin is built against, and the one its tests are.
const WORLD: &str = "plugin";
const TEST_WORLD: &str = "plugin-test";

const HEADER: &str =
    "// The types of tehas plugins, written by `cargo xtask plugin-types --root .`\n\
     // from api/wit. Do not edit: change the WIT and run it again.\n";

const TEST_HEADER: &str =
    "// The types of tehas plugin tests, written by `cargo xtask plugin-types --root .`\n\
     // from api/wit. Do not edit: change the WIT and run it again. Read it\n\
     // with tehas.d.ts, whose modules it does not repeat.\n";

/// The module of the prelude, `api/tehas-test.js`. `$<interface>` stands
/// for that interface's module, which the WIT names.
const PRELUDE_TYPES: &str = "declare module 'tehas-test' {
  export * as fake from '$fake';
  /** Registers a case. Its body runs when the tests run; a throw fails it. */
  export function test(name: string, body: () => void): void;
  export const assert: Assert;
  /** The export of the plugin-test world: a test file re-exports it. */
  export const tests: { run(filter: string | undefined): Case[] };
  export type Case = import('$tests').Case;
  export interface Assert {
    ok(value: unknown, message?: string): asserts value;
    /** Object.is. */
    equal<T>(actual: T, expected: T, message?: string): void;
    /** Records, arrays and bytes, compared by value. */
    deepEqual<T>(actual: T, expected: T, message?: string): void;
    /**
     * Answers what body threw. With a tag, it must be a host function's
     * error of that case.
     */
    throws(body: () => unknown, tag?: import('$types').Error['tag'], message?: string): unknown;
    fail(message?: string): never;
  }
}
";

/// The two files for the WIT under `root`.
#[derive(Debug)]
struct Types {
    plugin: Vec<u8>,
    test: Vec<u8>,
}

fn generate(root: &Path) -> Result<Types, String> {
    let dir = root.join(WIT);
    let at = |e: String| format!("{}: {e}", dir.display());
    let mut resolve = Resolve::default();
    let (package, _) = resolve.push_dir(&dir).map_err(|e| at(format!("{e:#}")))?;
    let select = |name| {
        resolve
            .select_world(&[package], Some(name))
            .map_err(|e| at(format!("{e:#}")))
    };
    let (world, test_world) = (select(WORLD)?, select(TEST_WORLD)?);
    let alias = alias(&resolve, world)?;
    let prelude = prelude(&resolve, test_world)?;
    let files = jco(&resolve, world, WORLD).map_err(at)?;
    let mut test_files = jco(&resolve, test_world, TEST_WORLD).map_err(at)?;
    test_files.retain(|(name, _)| !files.iter().any(|(n, _)| n == name));
    Ok(Types {
        plugin: join(HEADER, &alias, files)?,
        test: join(TEST_HEADER, &prelude, test_files)?,
    })
}

/// jco's declaration files for a world.
fn jco(resolve: &Resolve, world: WorldId, name: &str) -> Result<Vec<(String, Vec<u8>)>, String> {
    // jco's own defaults, which differ from the crate's: no nominal
    // resources, no error classes, one declaration for each interface.
    let config = TranspileConfig::builder()
        .opts(TranspileOpts {
            name: name.into(),
            guest: true,
            ..TranspileOpts::default()
        })
        .type_generation(
            TypeGenerationConfig::builder()
                .nominal_resources(false)
                .async_imports_may_return_sync(false)
                .typed_error_classes(false)
                .separate_interface_types(false)
                .build(),
        )
        .build();
    js_component_bindgen::generate_types_with_config(name, resolve.clone(), world, config)
        .map_err(|e| format!("{e:#}"))
}

/// The `tehas` module: each interface the world imports, as a namespace.
fn alias(resolve: &Resolve, world: WorldId) -> Result<String, String> {
    let mut out = String::from("declare module 'tehas' {\n");
    for (key, item) in &resolve.worlds[world].imports {
        let (WorldKey::Interface(id), WorldItem::Interface { .. }) = (key, item) else {
            return Err(format!("{WORLD}: an import that is no interface"));
        };
        let name = resolve.interfaces[*id]
            .name
            .as_deref()
            .ok_or_else(|| format!("{WORLD}: an import with no name"))?;
        let module = resolve
            .id_of(*id)
            .ok_or_else(|| format!("{WORLD}: no module name for {name}"))?;
        out.push_str(&format!("  export * as {name} from '{module}';\n"));
    }
    out.push_str("}\n");
    Ok(out)
}

/// `PRELUDE_TYPES` with each `$<interface>` the test world imports or
/// exports put as its module.
fn prelude(resolve: &Resolve, world: WorldId) -> Result<String, String> {
    let w = &resolve.worlds[world];
    let mut out = PRELUDE_TYPES.to_owned();
    for key in w.imports.keys().chain(w.exports.keys()) {
        let WorldKey::Interface(id) = key else {
            continue;
        };
        let Some(name) = resolve.interfaces[*id].name.as_deref() else {
            continue;
        };
        let module = resolve
            .id_of(*id)
            .ok_or_else(|| format!("{TEST_WORLD}: no module name for {name}"))?;
        out = out.replace(&format!("'${name}'"), &format!("'{module}'"));
    }
    match out.split("'$").nth(1) {
        Some(rest) => {
            let name = rest.split('\'').next().unwrap_or(rest);
            Err(format!("the prelude names {name}, which the world lacks"))
        }
        None => Ok(out),
    }
}

/// One file of jco's after `first`: the world's first, then the interfaces by name, each
/// without the `/// <reference path=...>` lines that tie them together.
fn join(header: &str, first: &str, mut files: Vec<(String, Vec<u8>)>) -> Result<Vec<u8>, String> {
    files.sort_by_key(|(name, _)| (name.contains('/'), name.clone()));
    if files.first().is_none_or(|(name, _)| name.contains('/')) {
        return Err("jco wrote no world file".into());
    }
    let mut out = format!("{header}\n{first}");
    for (name, bytes) in files {
        let text = String::from_utf8(bytes).map_err(|_| format!("{name}: not UTF-8"))?;
        out.push('\n');
        for line in text.lines() {
            if !line.starts_with("/// <reference path=") {
                out.push_str(line);
                out.push('\n');
            }
        }
    }
    Ok(out.into_bytes())
}

/// `cargo xtask plugin-types --root <dir>`: writes both files under `<dir>`,
/// or neither when the WIT does not make them.
pub fn write(root: &Path) -> Result<(), String> {
    let types = generate(root)?;
    for (file, text) in [(OUT, types.plugin), (TEST_OUT, types.test)] {
        let out = root.join(file);
        std::fs::write(&out, text).map_err(|e| format!("{}: {e}", out.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    #[test]
    fn the_committed_tehas_d_ts_is_what_plugin_types_writes() {
        let want = generate(&root()).unwrap().plugin;
        let have = std::fs::read(root().join(OUT)).unwrap_or_default();
        assert!(
            have == want,
            "{OUT} is not what api/wit makes: run `cargo xtask plugin-types --root .` and commit it"
        );
    }

    #[test]
    fn the_committed_tehas_test_d_ts_is_what_plugin_types_writes() {
        let want = generate(&root()).unwrap().test;
        let have = std::fs::read(root().join(TEST_OUT)).unwrap_or_default();
        assert!(
            have == want,
            "{TEST_OUT} is not what api/wit makes: run `cargo xtask plugin-types --root .` and commit it"
        );
    }

    /// The modules a d.ts declares, in order.
    fn modules(text: &str) -> Vec<&str> {
        text.lines()
            .filter_map(|l| l.strip_prefix("declare module '"))
            .filter_map(|l| l.strip_suffix("' {"))
            .collect()
    }

    #[test]
    fn the_test_types_add_to_tehas_d_ts_and_repeat_none_of_it() {
        let types = generate(&root()).unwrap();
        let plugin = String::from_utf8(types.plugin).unwrap();
        let test = String::from_utf8(types.test).unwrap();
        let last: Vec<&str> = modules(&test)
            .into_iter()
            .map(|m| m.rsplit('/').next().unwrap_or(m))
            .collect();
        assert_eq!(
            last,
            [
                "tehas-test",
                "plugin-test@2.0.0",
                "fake@2.0.0",
                "tests@2.0.0"
            ]
        );
        let repeated: Vec<&str> = modules(&test)
            .into_iter()
            .filter(|m| modules(&plugin).contains(m))
            .collect();
        assert!(repeated.is_empty(), "declared twice: {repeated:?}");
    }

    /// The values a module's text exports: `export function x`, `export
    /// const x`, `export * as x` and `export { x }`, not its types.
    fn values(text: &str) -> Vec<String> {
        let mut out = Vec::new();
        for line in text.lines().map(str::trim_start) {
            let Some(rest) = line.strip_prefix("export ") else {
                continue;
            };
            let names = if let Some(list) = rest.strip_prefix('{') {
                list.split('}').next().unwrap_or("").split(',').collect()
            } else if let Some(r) = ["function ", "const ", "* as "]
                .iter()
                .find_map(|p| rest.strip_prefix(p))
            {
                vec![r]
            } else {
                vec![]
            };
            for name in names {
                let name = name.rsplit(" as ").next().unwrap_or(name);
                let name: String = name
                    .trim()
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                out.push(name);
            }
        }
        out.sort();
        out
    }

    #[test]
    fn the_prelude_names_only_interfaces_of_its_world() {
        let mut resolve = Resolve::default();
        let (package, _) = resolve.push_dir(root().join(WIT)).unwrap();
        let plugin = resolve.select_world(&[package], Some(WORLD)).unwrap();
        let err = prelude(&resolve, plugin).unwrap_err();
        assert_eq!(err, "the prelude names fake, which the world lacks");
    }

    #[test]
    fn the_prelude_exports_what_its_types_declare() {
        let js = std::fs::read_to_string(root().join(PRELUDE)).unwrap();
        let block = &PRELUDE_TYPES[..PRELUDE_TYPES.find("\n}\n").unwrap()];
        assert_eq!(values(&js), values(block));
        assert_eq!(values(&js), ["assert", "fake", "test", "tests"]);
        assert_eq!(
            values("export { a, b as c };\nexport type T = 1;\n  export function f(x)"),
            ["a", "c", "f"]
        );
    }

    #[test]
    fn tehas_names_each_interface_the_world_imports() {
        let text = String::from_utf8(generate(&root()).unwrap().plugin).unwrap();
        let start = text.find("declare module 'tehas' {\n").unwrap();
        let block = &text[start..start + text[start..].find("\n}\n").unwrap()];
        let names: Vec<&str> = block
            .lines()
            .skip(1)
            .map(|l| l.split_whitespace().nth(3).unwrap())
            .collect();
        assert_eq!(names, ["types", "fs", "git", "model", "run", "wasm", "log"]);
        for (line, name) in block.lines().skip(1).zip(&names) {
            assert!(line.ends_with(&format!("/{name}@2.0.0';")), "{line}");
        }
        assert!(!block.contains("driver"), "the export is not imported");
    }

    #[test]
    fn the_files_join_world_first_without_their_references() {
        let files = vec![
            (
                "interfaces/b.d.ts".to_owned(),
                b"/// <reference path=\"./x\" />\nb\n".to_vec(),
            ),
            ("interfaces/a.d.ts".to_owned(), b"a\n".to_vec()),
            (
                "plugin.d.ts".to_owned(),
                b"/// <reference path=\"./interfaces/a.d.ts\" />\nw".to_vec(),
            ),
        ];
        let out = String::from_utf8(join("H\n", "ALIAS\n", files).unwrap()).unwrap();
        assert_eq!(out, "H\n\nALIAS\n\nw\n\na\n\nb\n");
        assert!(join("", "", vec![("interfaces/a.d.ts".into(), vec![])]).is_err());
        assert!(join("", "", vec![]).is_err());
    }

    #[test]
    fn a_wit_that_does_not_parse_names_its_folder() {
        let dir = tehas_core::testdir::TestDir::new("plugin-types-bad-wit");
        std::fs::create_dir_all(dir.join(WIT)).unwrap();
        std::fs::write(
            dir.join(WIT).join("a.wit"),
            "package a:b;\nworld plugin {\n",
        )
        .unwrap();
        let err = generate(&dir).unwrap_err();
        assert!(err.contains("api/wit"), "{err}");
    }
}
