//! The table words the test files ask for: labels from `host/labels.tsv`,
//! markers from `host/markers.tsv`, each table the one owner of its words (R1).

/// The label of the port word `word`, as `host/labels.tsv`, the labels' one
/// owner, spells it.
#[allow(dead_code)] // each test file uses a part of this module
pub fn label_of(word: &str) -> &'static str {
    include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../host/labels.tsv"
    ))
    .lines()
    .find(|l| l.split('\t').next_back() == Some(word))
    .unwrap_or_else(|| panic!("no port word {word} in host/labels.tsv"))
    .split('\t')
    .next()
    .unwrap()
}

/// The open text of the row of kind `kind` in `host/markers.tsv`, the
/// markers' one owner.
#[allow(dead_code)] // each test file uses a part of this module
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

/// The close text of the block row of kind `kind` in `host/markers.tsv`.
#[allow(dead_code)] // each test file uses a part of this module
pub fn close(kind: &str) -> &'static str {
    include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../host/markers.tsv"
    ))
    .lines()
    .filter(|l| !l.starts_with('#') && !l.is_empty())
    .find(|l| l.split('\t').next() == Some(kind))
    .and_then(|l| l.split('\t').nth(2))
    .filter(|c| !c.is_empty())
    .unwrap_or_else(|| panic!("no block row {kind} in host/markers.tsv"))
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
#[allow(dead_code)] // each test file uses a part of this module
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

/// A question marker's words before its issue: what a gh log line holds.
#[allow(dead_code)] // each test file uses a part of this module
pub fn ask_words(kind: &str) -> String {
    let m = marker("Question", &[("kind", kind), ("issue", "0"), ("turn", "0")]);
    let body = m.strip_prefix("<!-- ").unwrap_or(&m);
    body[..body.find(" issue=").unwrap()].to_string()
}

/// A template of `tests/fixtures/templates/` rendered: the trailing newline
/// trimmed, each `@TOKEN@` replaced with its value in order, then a check
/// that no token is left. A token with no pair names itself in the panic.
#[allow(dead_code)] // each test file uses a part of this module
pub fn render(tpl: &str, pairs: &[(&str, &str)]) -> String {
    let mut out = tpl.trim_end().to_string();
    for (token, value) in pairs {
        out = out.replace(token, value);
    }
    let mut at = 0;
    while let Some(i) = out[at..].find('@') {
        let name = &out[at + 1 + i..];
        let len = name.bytes().take_while(|b| b.is_ascii_uppercase()).count();
        if len > 0 && name.as_bytes().get(len) == Some(&b'@') {
            panic!("token @{}@ left in a template", &name[..len]);
        }
        at += i + 1;
    }
    out
}
