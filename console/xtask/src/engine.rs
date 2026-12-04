//! engine-check: the check .github/workflows/engine.yml runs on the plugin
//! engine it built, before the engine is attested and published.

use std::collections::BTreeSet;
use std::path::Path;

/// What the `plugin` world of api/wit lets the engine import and export.
pub struct Allowed {
    pub imports: BTreeSet<String>,
    pub exports: BTreeSet<String>,
}

pub fn allowed(_wit: &Path) -> Result<Allowed, String> {
    Ok(Allowed {
        imports: BTreeSet::new(),
        exports: BTreeSet::new(),
    })
}

pub fn refusals(_listing: &str, _allowed: &Allowed) -> Result<Vec<String>, String> {
    Ok(Vec::new())
}

pub fn name(_engine: &[u8]) -> String {
    String::new()
}

pub fn check(_args: &[String]) -> Result<String, (u8, String)> {
    Ok(String::new())
}

#[cfg(test)]
mod tests;
