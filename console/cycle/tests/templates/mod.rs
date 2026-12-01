//! The template harness of the cycle test files: one render for the
//! `@TOKEN@` templates in `tests/fixtures/templates/`.

/// A template rendered: the trailing newline trimmed, each `@TOKEN@`
/// replaced with its value in order, then a check that no token is left.
/// A token with no pair names itself in the panic.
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
