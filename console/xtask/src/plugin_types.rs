//! plugin-types: `api/tehas.d.ts`, the types a plugin's driver is written
//! against, from the `tehas:plugin` world in `api/wit`. The declarations are
//! what `jco guest-types` writes, with jco's defaults (js-component-bindgen
//! in guest mode, pinned in ../Cargo.toml), put in one file: a `tehas` module first, then jco's
//! world file without its references, then its interface files by name.
//!
//! `tehas` is the name a driver imports (operator spec, floating part 2):
//! one namespace for each interface the world imports, re-exported from its
//! `tehas:plugin/<interface>@<version>` module.

use std::path::Path;

use js_component_bindgen::{TranspileConfig, TranspileOpts, TypeGenerationConfig};
use wit_parser::{Resolve, WorldItem, WorldKey};

/// The WIT, relative to the repository.
const WIT: &str = "api/wit";

/// The file written, relative to the repository.
const OUT: &str = "api/tehas.d.ts";

/// The world a plugin is built against.
const WORLD: &str = "plugin";

const HEADER: &str = "// The types of tehas plugins, written by `cargo xtask plugin-types` from\n\
                      // api/wit. Do not edit: change the WIT and run it again.\n";

/// The text of `api/tehas.d.ts` for the WIT under `root`.
fn generate(root: &Path) -> Result<Vec<u8>, String> {
    let dir = root.join(WIT);
    let mut resolve = Resolve::default();
    let (package, _) = resolve
        .push_dir(&dir)
        .map_err(|e| format!("{}: {e:#}", dir.display()))?;
    let world = resolve
        .select_world(&[package], Some(WORLD))
        .map_err(|e| format!("{}: {e:#}", dir.display()))?;
    let alias = alias(&resolve, world)?;
    // jco's own defaults, which differ from the crate's: no nominal
    // resources, no error classes, one declaration for each interface.
    let config = TranspileConfig::builder()
        .opts(TranspileOpts {
            name: WORLD.into(),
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
    let files = js_component_bindgen::generate_types_with_config(WORLD, resolve, world, config)
        .map_err(|e| format!("{}: {e:#}", dir.display()))?;
    join(&alias, files)
}

/// The `tehas` module: each interface the world imports, as a namespace.
fn alias(resolve: &Resolve, world: wit_parser::WorldId) -> Result<String, String> {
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

/// One file of jco's: the world's first, then the interfaces by name, each
/// without the `/// <reference path=...>` lines that tie them together.
fn join(alias: &str, mut files: Vec<(String, Vec<u8>)>) -> Result<Vec<u8>, String> {
    files.sort_by_key(|(name, _)| (name.contains('/'), name.clone()));
    if files.first().is_none_or(|(name, _)| name.contains('/')) {
        return Err("jco wrote no world file".into());
    }
    let mut out = format!("{HEADER}\n{alias}");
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

/// `cargo xtask plugin-types`: writes `api/tehas.d.ts` under `root`.
pub fn write(root: &Path) -> Result<(), String> {
    let text = generate(root)?;
    let out = root.join(OUT);
    std::fs::write(&out, text).map_err(|e| format!("{}: {e}", out.display()))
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
        let want = generate(&root()).unwrap();
        let have = std::fs::read(root().join(OUT)).unwrap_or_default();
        assert!(
            have == want,
            "{OUT} is not what api/wit makes: run `cargo xtask plugin-types` and commit it"
        );
    }

    #[test]
    fn tehas_names_each_interface_the_world_imports() {
        let text = String::from_utf8(generate(&root()).unwrap()).unwrap();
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
        let out = String::from_utf8(join("ALIAS\n", files).unwrap()).unwrap();
        assert_eq!(out, format!("{HEADER}\nALIAS\n\nw\n\na\n\nb\n"));
        assert!(join("", vec![("interfaces/a.d.ts".into(), vec![])]).is_err());
        assert!(join("", vec![]).is_err());
    }

    #[test]
    fn a_wit_that_does_not_parse_names_its_folder() {
        let dir = std::env::temp_dir().join(format!("plugin-types-{}", std::process::id()));
        std::fs::create_dir_all(dir.join(WIT)).unwrap();
        std::fs::write(
            dir.join(WIT).join("a.wit"),
            "package a:b;\nworld plugin {\n",
        )
        .unwrap();
        let err = generate(&dir).unwrap_err();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(err.contains("api/wit"), "{err}");
    }
}
