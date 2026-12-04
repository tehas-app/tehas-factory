//! adapter-wit: `api/adapter/adapter.wit`, the adapter's world
//! `tehas:adapter@2.0.0`, written from the traits and types of
//! `console/ports` (docs/specs/2026-11-25-plugins-2.0.0-operator.md, 10.2).
//! No type is written twice by hand: the ports own each one, and the gate
//! fails when the committed WIT is not what this writes.

use std::path::Path;

/// The file written, relative to the repository.
pub const OUT: &str = "api/adapter/adapter.wit";

/// What of the ports the world holds.
pub struct World {
    /// Each handle in the world: the trait, and the method of `Site` that
    /// makes it.
    pub handles: &'static [(&'static str, &'static str)],
    /// The methods of `Site` the world holds besides its handles.
    pub site: &'static [&'static str],
    /// Methods core answers itself, never asked of an adapter.
    pub cores: &'static [(&'static str, &'static str)],
}

/// The world as it stands.
pub const PORTS: World = World {
    handles: &[],
    site: &[],
    cores: &[],
};

/// The WIT of `world` from the ports' sources, each a file's name and text.
pub fn render(_world: &World, _sources: &[(String, String)]) -> Result<String, String> {
    Err("not written yet".into())
}

/// The WIT of the world from `console/ports/src` under `root`.
pub fn generate(_root: &Path) -> Result<String, String> {
    Err("not written yet".into())
}

/// `cargo xtask adapter-wit --root <dir>`: writes `OUT` under `<dir>`.
pub fn write(root: &Path) -> Result<(), String> {
    let text = generate(root)?;
    let out = root.join(OUT);
    std::fs::write(&out, text).map_err(|e| format!("{}: {e}", out.display()))
}

#[cfg(test)]
mod tests;
