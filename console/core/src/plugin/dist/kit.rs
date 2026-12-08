//! The kit's Solid, which the gate serves as `solid-js` and
//! `@solidjs/web` through the import map it writes
//! (`console/plugin/src/gate.rs`, floating 6.3): vetting holds every name
//! a plugin's view or a listed library takes from those two packages to
//! what this module actually exports. The library file of the release is
//! the one owner of the names; this reads them from it, as the kit check
//! of `console/ops/src/update/kit.rs` does, and a law holds the two reads
//! equal.

/// The names the library exports: its closing `export{a as B,…}`.
pub fn exports(library: &str) -> Vec<String> {
    let Some(at) = library.rfind("export{") else {
        return Vec::new();
    };
    let list = &library[at + "export{".len()..];
    let list = &list[..list.find('}').unwrap_or(list.len())];
    list.split(',')
        .filter_map(|item| item.split(" as ").last())
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names are the library's closing `export{…}` list, `a as B` by
    /// its outward name, and none of them from a string or a comment.
    #[test]
    fn the_exports_are_read_from_the_closing_export_list() {
        assert_eq!(
            exports("var a;export{a as For,b as html,x};"),
            ["For", "html", "x"]
        );
        // Only the last one counts: earlier lists belong to inner modules.
        assert_eq!(exports("export{a as one};var b;export{a as two};"), ["two"]);
        assert_eq!(exports("export{a as one"), ["one"]);
        assert_eq!(exports("no export here"), Vec::<String>::new());
    }
}
