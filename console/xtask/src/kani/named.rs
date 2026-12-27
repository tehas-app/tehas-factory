//! The list of the proofs' names, `.tehas/kani-proofs.txt`. The sources and
//! Kani's own list lose a proof together, so a deleted one is seen only where
//! its name still stands.

use std::collections::BTreeSet;

use super::Proof;

/// The list, from the root of the checkout.
pub const FILE: &str = ".tehas/kani-proofs.txt";

/// Holds the text of the list to `tree`, the proofs of the sources, both ways.
/// `Err` has a line for each proof that only one of them has.
pub fn held(text: &str, tree: &[Proof]) -> Result<(), String> {
    let mut named = Vec::new();
    for line in text.lines().filter(|l| !l.starts_with('#')) {
        let Some((file, name)) = line.split_once(' ') else {
            return Err(format!("{FILE}: not a file and a proof: {line:?}"));
        };
        named.push((file.to_string(), name.to_string()));
    }
    let mut wrong = Vec::new();
    for two in named.windows(2).filter(|two| two[0] >= two[1]) {
        let (file, name) = &two[1];
        wrong.push(format!("{FILE}: {name} of {file} is twice or out of order"));
    }
    let named: BTreeSet<&Proof> = named.iter().collect();
    let tree: BTreeSet<&Proof> = tree.iter().collect();
    for (file, name) in named.difference(&tree) {
        wrong.push(format!(
            "{name} of {file} is gone from the sources and still in {FILE}: \
             put the proof back, or have its line's end approved like a gate file"
        ));
    }
    for (file, name) in tree.difference(&named) {
        wrong.push(format!(
            "{name} of {file} is not in {FILE}: add the line \"{file} {name}\""
        ));
    }
    if wrong.is_empty() {
        Ok(())
    } else {
        Err(wrong.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(names: &[&str]) -> Vec<Proof> {
        let proof = |n: &&str| ("a/src/p.rs".to_string(), format!("p::{n}"));
        names.iter().map(proof).collect()
    }

    const LIST: &str = "# The head.\na/src/p.rs p::one\na/src/p.rs p::two\n";

    #[test]
    fn a_proof_that_only_one_side_has_is_named() {
        assert_eq!(held(LIST, &tree(&["one", "two"])), Ok(()));
        let gone = "p::two of a/src/p.rs is gone from the sources and still in \
            .tehas/kani-proofs.txt: put the proof back, or have its line's end \
            approved like a gate file";
        let new = "p::six of a/src/p.rs is not in .tehas/kani-proofs.txt: \
            add the line \"a/src/p.rs p::six\"";
        assert_eq!(held(LIST, &tree(&["one"])).unwrap_err(), gone);
        assert_eq!(held(LIST, &tree(&["one", "six", "two"])).unwrap_err(), new);
        // A renamed one is both.
        assert_eq!(
            held(LIST, &tree(&["one", "six"])).unwrap_err(),
            format!("{gone}\n{new}")
        );
    }

    #[test]
    fn a_line_twice_or_out_of_order_or_of_another_form_is_named() {
        let both = tree(&["one", "two"]);
        for lines in ["p::one\np::one\np::two", "p::two\np::one"] {
            let list = lines.replace("p::", "a/src/p.rs p::");
            assert_eq!(
                held(&list, &both).unwrap_err(),
                ".tehas/kani-proofs.txt: p::one of a/src/p.rs is twice or out of order"
            );
        }
        assert_eq!(
            held("p::one\n", &both).unwrap_err(),
            ".tehas/kani-proofs.txt: not a file and a proof: \"p::one\""
        );
    }
}
