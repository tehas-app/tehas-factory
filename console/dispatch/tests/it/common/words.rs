//! The table words the test files ask for: markers from `host/markers.tsv`, the
//! one owner of its words (R1).

/// The open text of the row of kind `kind` in `host/markers.tsv`, the
/// markers' one owner.
pub fn open(kind: &str) -> &'static str {
    include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../host/markers.tsv"
    ))
    .lines()
    .filter(|l| !l.starts_with('#') && !l.is_empty())
    .find_map(|l| {
        let mut c = l.split('\t');
        (c.next() == Some(kind)).then(|| c.next()).flatten()
    })
    .unwrap_or_else(|| panic!("no row {kind} in host/markers.tsv"))
}

/// The fields the row of `kind` marks optional: each clause of its fields
/// column names its field first, a `?` after the name.
fn optional(kind: &str) -> Vec<&'static str> {
    include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../host/markers.tsv"
    ))
    .lines()
    .filter(|l| !l.starts_with('#') && !l.is_empty())
    .find(|l| l.split('\t').next() == Some(kind))
    .map(|l| {
        l.split('\t')
            .nth(3)
            .unwrap_or("")
            .split(';')
            .filter_map(|clause| clause.trim().split(' ').next()?.strip_suffix('?'))
            .collect()
    })
    .unwrap_or_default()
}

/// The marker of `kind` as its row writes it, each `{name}` of `fields`
/// given its value. A field the row marks optional (`name?`) and not given
/// is left out with the space before it; a field not marked optional panics
/// when not given, so a misspelt name cannot pass a `lacks` check vacuously.
pub fn marker(kind: &str, fields: &[(&str, &str)]) -> String {
    let opt = optional(kind);
    open(kind)
        .split(' ')
        .filter_map(|w| {
            let w = fields
                .iter()
                .fold(w.to_string(), |w, (n, v)| w.replace(&format!("{{{n}}}"), v));
            if w.contains('{') {
                let name = &w[w.find('{').unwrap() + 1..w.find('}').unwrap()];
                assert!(
                    opt.contains(&name),
                    "host/markers.tsv row {kind}: field {name} is not optional and not given"
                );
                None
            } else {
                Some(w)
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}
