//! The Kani proofs that the sources name, read from the sources alone, so that
//! a proof which Kani does not list is missed by name and no number of them is
//! written down anywhere.

use std::collections::BTreeMap;
use std::path::Path;

use proc_macro2::{TokenStream, TokenTree};
use quote::ToTokens;

/// A proof: the source file, from the workspace's folder, and Kani's name for
/// the proof, its path in its crate.
pub type Proof = (String, String);

/// Every proof under the `src` of a crate of `workspace`, sorted.
pub fn of(workspace: &Path) -> Result<Vec<Proof>, String> {
    let mut proofs = Vec::new();
    for krate in entries(workspace)? {
        let src = workspace.join(&krate).join("src");
        if src.is_dir() {
            files(&src, &format!("{krate}/src"), &mut Vec::new(), &mut proofs)?;
        }
    }
    proofs.sort();
    Ok(proofs)
}

fn entries(dir: &Path) -> Result<Vec<String>, String> {
    let read = || -> std::io::Result<Vec<String>> {
        let mut names = Vec::new();
        for entry in std::fs::read_dir(dir)? {
            names.push(entry?.file_name().to_string_lossy().into_owned());
        }
        Ok(names)
    };
    let mut names = read().map_err(|e| format!("{}: {e}", dir.display()))?;
    names.sort();
    Ok(names)
}

/// The proofs of the files in `dir`, which the workspace calls `shown`, in the
/// module `path`.
fn files(
    dir: &Path,
    shown: &str,
    path: &mut Vec<String>,
    proofs: &mut Vec<Proof>,
) -> Result<(), String> {
    for name in entries(dir)? {
        let (at, shown) = (dir.join(&name), format!("{shown}/{name}"));
        if at.is_dir() {
            path.push(name);
            files(&at, &shown, path, proofs)?;
            path.pop();
        } else if let Some(stem) = name.strip_suffix(".rs") {
            let text = std::fs::read_to_string(&at).map_err(|e| format!("{shown}: {e}"))?;
            let mut path = path.clone();
            if stem != "mod" && !(path.is_empty() && matches!(stem, "lib" | "main")) {
                path.push(stem.to_string());
            }
            let found = in_file(&text, path).map_err(|e| format!("{shown}: {e}"))?;
            proofs.extend(found.into_iter().map(|n| (shown.clone(), n)));
        }
    }
    Ok(())
}

/// The names of the proofs in the text of the file of the module `path`.
/// A proof in a place that this does not read is refused, not left out.
fn in_file(text: &str, path: Vec<String>) -> Result<Vec<String>, String> {
    if !text.contains("kani") {
        return Ok(Vec::new());
    }
    let file = syn::parse_file(text).map_err(|e| e.to_string())?;
    if marked(file.to_token_stream(), &["should_panic"]) > 0 {
        return Err(
            "kani::should_panic is not taken: Kani ends such a proof with more words than \
             SUCCESSFUL, and kani-ran takes that one alone for a good end"
                .to_string(),
        );
    }
    let all = marks(file.to_token_stream());
    let mut reader = Reader {
        path,
        ..Reader::default()
    };
    reader.items(&file.items)?;
    if reader.marks != all {
        return Err(format!(
            "{all} proofs are marked, {} of them in a place that can be read",
            reader.marks
        ));
    }
    if let Some((name, _)) = reader.macros.iter().find(|(_, m)| m.rows == 0) {
        return Err(format!("{name}! makes proofs and no row calls for them"));
    }
    Ok(reader.names)
}

/// How many times `kani::proof` or `kani::proof_for_contract` stands in
/// `tokens`.
fn marks(tokens: TokenStream) -> usize {
    marked(tokens, &["proof", "proof_for_contract"])
}

/// How many times `kani::` stands in `tokens` before one of `words`.
fn marked(tokens: TokenStream, words: &[&str]) -> usize {
    let mut flat = Vec::new();
    flatten(tokens, &mut flat);
    flat.windows(4)
        .filter(|w| w[0] == "kani" && w[1] == ":" && w[2] == ":")
        .filter(|w| words.contains(&w[3].as_str()))
        .count()
}

fn flatten(tokens: TokenStream, flat: &mut Vec<String>) {
    for t in tokens {
        match t {
            TokenTree::Group(g) => flatten(g.stream(), flat),
            other => flat.push(other.to_string()),
        }
    }
}

/// A macro that makes proofs.
struct Maker {
    /// How many proofs a row makes.
    each: usize,
    /// How many rows call it.
    rows: usize,
}

#[derive(Default)]
struct Reader {
    path: Vec<String>,
    /// The macros of the file that make proofs.
    macros: BTreeMap<String, Maker>,
    names: Vec<String>,
    /// The marks of the proofs read so far.
    marks: usize,
}

impl Reader {
    fn items(&mut self, items: &[syn::Item]) -> Result<(), String> {
        for item in items {
            match item {
                syn::Item::Fn(f) => {
                    let n: usize = f.attrs.iter().map(|a| marks(a.to_token_stream())).sum();
                    if n > 0 {
                        self.marks += n;
                        self.name(&f.sig.ident);
                    }
                }
                syn::Item::Mod(m) => {
                    if let Some((_, items)) = &m.content {
                        self.path.push(m.ident.to_string());
                        self.items(items)?;
                        self.path.pop();
                    }
                }
                syn::Item::Macro(m) => self.of_macro(m)?,
                _ => {}
            }
        }
        Ok(())
    }

    fn name(&mut self, ident: &impl ToString) {
        let mut path = self.path.clone();
        path.push(ident.to_string());
        self.names.push(path.join("::"));
    }

    /// A macro that makes proofs, or a call of one: rows of `name name = ...;`,
    /// a name for each proof that a row makes.
    fn of_macro(&mut self, m: &syn::ItemMacro) -> Result<(), String> {
        if let Some(ident) = &m.ident {
            let n = marks(m.mac.tokens.clone());
            if n > 0 {
                self.marks += n;
                let maker = Maker { each: n, rows: 0 };
                self.macros.insert(ident.to_string(), maker);
            }
            return Ok(());
        }
        let called = m.mac.path.to_token_stream().to_string();
        let Some(each) = self.macros.get(&called).map(|m| m.each) else {
            return Ok(());
        };
        let mut rows = 0;
        let mut row = Vec::new();
        let mut named = false;
        for t in m.mac.tokens.clone() {
            match t {
                TokenTree::Punct(p) if p.as_char() == '=' => named = true,
                TokenTree::Punct(p) if p.as_char() == ';' => {
                    if !named || row.len() != each {
                        return Err(format!("a row of {called}! does not name {each} proofs"));
                    }
                    row.drain(..).for_each(|n| self.name(&n));
                    named = false;
                    rows += 1;
                }
                TokenTree::Ident(i) if !named => row.push(i),
                _ if named => {}
                other => return Err(format!("{called}! has {other} among its names")),
            }
        }
        if let Some(maker) = self.macros.get_mut(&called) {
            maker.rows += rows;
        }
        if row.is_empty() {
            Ok(())
        } else {
            Err(format!("the last row of {called}! has no end"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Result<Vec<String>, String> {
        in_file(text, vec!["a".to_string()])
    }

    #[test]
    fn a_proof_has_the_path_of_its_modules() {
        // The gate's shell test looks for code under the switch: `@` is its name.
        let text = "
            #[cfg(@)]
            mod proofs {
                /// kani::proof in words is none.
                #[kani::proof]
                #[kani::unwind(3)]
                fn one() {}
                fn helper() {}
                mod deep {
                    #[cfg_attr(@, @::proof)]
                    fn two() {}
                    #[kani::proof_for_contract(super::helper)]
                    fn three() {}
                }
            }
            #[cfg(test)]
            fn four() {}";
        assert_eq!(
            read(&text.replace('@', "kani")).unwrap(),
            [
                "a::proofs::one",
                "a::proofs::deep::two",
                "a::proofs::deep::three"
            ]
        );
        assert_eq!(read("fn kanister() {}").unwrap(), [""; 0]);
    }

    const TWO: &str = "macro_rules! two { (@(@a:ident @b:ident = @i:literal;)*) => { @(
        #[kani::proof] fn @a() {} #[kani::proof] fn @b() {} )* } }";

    fn two(rows: &str) -> Result<Vec<String>, String> {
        read(&format!("{} two! {{ {rows} }}", TWO.replace('@', "\u{24}")))
    }

    #[test]
    fn a_row_of_a_macro_names_each_proof_it_makes() {
        assert_eq!(
            two("x y = 0; z w = 1;").unwrap(),
            ["a::x", "a::y", "a::z", "a::w"]
        );
        for (rows, why) in [
            ("x = 0;", "a row of two! does not name 2 proofs"),
            ("x y;", "a row of two! does not name 2 proofs"),
            ("x y = 0", "the last row of two! has no end"),
            ("x, y = 0;", "two! has , among its names"),
        ] {
            assert_eq!(two(rows).unwrap_err(), why, "{rows}");
        }
    }

    #[test]
    fn a_macro_of_proofs_that_no_row_calls_is_refused() {
        let why = "two! makes proofs and no row calls for them";
        assert_eq!(two("").unwrap_err(), why);
        let alone = TWO.replace('@', "\u{24}");
        assert_eq!(read(&alone).unwrap_err(), why);
    }

    #[test]
    fn a_proof_that_should_panic_is_refused_with_the_reason() {
        let why = read("#[kani::proof] #[kani::should_panic] fn x() {}").unwrap_err();
        assert!(
            why.starts_with("kani::should_panic is not taken: "),
            "{why}"
        );
    }

    #[test]
    fn a_proof_where_none_is_read_is_refused() {
        let text = "struct S; impl S { #[kani::proof] fn hidden() {} }";
        assert_eq!(
            read(text).unwrap_err(),
            "1 proofs are marked, 0 of them in a place that can be read"
        );
    }

    #[test]
    fn a_file_gives_its_place_and_its_module() {
        let dir = std::env::temp_dir().join(format!("xtask-kani-tree-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (file, name) in [
            ("one/src/lib.rs", "root"),
            ("one/src/deep.rs", "beside"),
            ("one/src/deep/mod.rs", "within"),
            ("one/src/deep/er.rs", "deeper"),
        ] {
            let at = dir.join(file);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, format!("#[kani::proof] fn {name}() {{}}")).unwrap();
        }
        let got = of(&dir).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        let got: Vec<_> = got.iter().map(|(f, n)| (f.as_str(), n.as_str())).collect();
        assert_eq!(
            got,
            [
                ("one/src/deep.rs", "deep::beside"),
                ("one/src/deep/er.rs", "deep::er::deeper"),
                ("one/src/deep/mod.rs", "deep::within"),
                ("one/src/lib.rs", "root"),
            ]
        );
    }
}
