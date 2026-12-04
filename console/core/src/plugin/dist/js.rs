//! What vetting reads of one JavaScript file of a plugin's `dist/`, without
//! running it (plugin spec 2.0.0, part 3): the modules it imports, what it
//! uses of the `tehas` API, and the spellings it refuses: `eval` and
//! `Function` as any name, a call of `.constructor`, an HTML-like comment
//! and a source map. A lexer, not a parser, and a vetting aid, not the
//! fence: a file this cannot lex is refused, and what a lexer cannot see
//! (a computed property, a string timer) is left to the run time checks.

use std::collections::BTreeSet;

/// One module a file imports, as written, and its line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Import {
    pub spec: String,
    pub line: usize,
}

/// What a file uses of the `tehas` API: an interface and one of its
/// functions, or the whole interface where the file passes it on. `None` as
/// the interface is all of them.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Use {
    pub interface: Option<String>,
    pub function: Option<String>,
}

/// What a file holds, as vetting reads it.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Facts {
    pub imports: Vec<Import>,
    pub uses: BTreeSet<Use>,
    /// Each rule of the readable-code part the file breaks, with its line.
    pub refusals: Vec<String>,
}

/// The module that is the plugins' API.
pub const TEHAS: &str = "tehas";

/// Reserved words that end no value: a `/` after one, where it is not a
/// property's name, starts a regular expression.
const BEFORE_REGEX: [&str; 31] = [
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "enum",
    "export",
    "extends",
    "finally",
    "for",
    "function",
    "if",
    "import",
    "in",
    "instanceof",
    "new",
    "return",
    "switch",
    "throw",
    "try",
    "typeof",
    "var",
    "void",
    "while",
    "with",
];

/// Words that are keywords in some code and names in other: a `/` after
/// one could divide or start a regular expression.
const EITHER: [&str; 11] = [
    "of",
    "yield",
    "await",
    "let",
    "static",
    "implements",
    "interface",
    "package",
    "private",
    "protected",
    "public",
];

#[derive(Clone, Debug, PartialEq, Eq)]
enum Tok {
    Name(String),
    Punct(char),
    /// `++` or `--`, after which a `/` divides.
    Step,
    Str(String),
    /// A number, a template's text or a regular expression: nothing vetting
    /// reads, but a value all the same.
    Value,
    /// A template's text up to a `${`, after which a `/` starts a regular
    /// expression.
    Head,
}

#[derive(Debug)]
struct Token {
    tok: Tok,
    line: usize,
}

/// Read `text`. Err: it cannot be lexed, with the line and why.
pub fn read(text: &str) -> Result<Facts, String> {
    let (toks, mut refusals) = lex(text)?;
    let mut f = Facts::default();
    // Where each local name of the tehas API points: an interface, or the
    // whole API (a namespace or a default import).
    let mut bound: Bound = Vec::new();
    let mut declared: Vec<std::ops::Range<usize>> = Vec::new();
    let name = |k: usize| match toks.get(k).map(|t| &t.tok) {
        Some(Tok::Name(n)) => Some(n.as_str()),
        _ => None,
    };
    let punct = |k: usize, c: char| toks.get(k).is_some_and(|t| t.tok == Tok::Punct(c));
    let is_prop = |k: usize| is_prop(&toks, k);
    for k in 0..toks.len() {
        let line = toks[k].line;
        match name(k) {
            Some("import") if !is_prop(k) => {
                if punct(k + 1, '.') {
                    continue;
                }
                if punct(k + 1, '(') {
                    match toks.get(k + 2).map(|t| &t.tok) {
                        Some(Tok::Str(s)) if punct(k + 3, ')') || punct(k + 3, ',') => {
                            if s == TEHAS {
                                f.uses.insert(Use {
                                    interface: None,
                                    function: None,
                                });
                            }
                            f.imports.push(Import {
                                spec: s.clone(),
                                line,
                            });
                        }
                        _ => refusals.push(format!(
                            "line {line}: an import() of a computed name, which vetting cannot follow"
                        )),
                    }
                    continue;
                }
                let (end, spec, bindings) = clause(&toks, k + 1)
                    .ok_or_else(|| format!("line {line}: an import vetting cannot read"))?;
                if spec == TEHAS {
                    bound.extend(bindings);
                }
                f.imports.push(Import { spec, line });
                declared.push(k..end);
            }
            Some("export") if !is_prop(k) && (punct(k + 1, '*') || punct(k + 1, '{')) => {
                if let Some((end, spec, _)) = clause(&toks, k + 1) {
                    if spec == TEHAS {
                        f.uses.insert(Use {
                            interface: None,
                            function: None,
                        });
                    }
                    f.imports.push(Import { spec, line });
                    declared.push(k..end);
                }
            }
            Some("eval") => refusals.push(format!("line {line}: eval")),
            Some("Function") => refusals.push(format!("line {line}: the Function constructor")),
            Some("constructor") if is_prop(k) && punct(k + 1, '(') => refusals.push(format!(
                "line {line}: a call of .constructor, which can reach the Function constructor"
            )),
            _ => {}
        }
    }
    for (k, t) in toks.iter().enumerate() {
        let Tok::Name(n) = &t.tok else { continue };
        if is_prop(k) || declared.iter().any(|r| r.contains(&k)) {
            continue;
        }
        let Some((_, target)) = bound.iter().find(|(local, _)| local == n) else {
            continue;
        };
        let member = |at: usize| {
            if punct(at, '.') {
                name(at + 1).map(String::from)
            } else {
                None
            }
        };
        let u = match target {
            Some(interface) => Use {
                interface: Some(interface.clone()),
                function: member(k + 1),
            },
            None => match member(k + 1) {
                Some(interface) => Use {
                    interface: Some(interface),
                    function: member(k + 3),
                },
                None => Use {
                    interface: None,
                    function: None,
                },
            },
        };
        f.uses.insert(u);
    }
    f.refusals = refusals;
    Ok(f)
}

/// An import's or a re-export's clause from `k`, up to its module: where it
/// ends, the module, and the local names it binds, each to an interface or
/// (None) to the whole module. None: no module follows.
fn clause(toks: &[Token], k: usize) -> Option<(usize, String, Bound)> {
    let mut bound = Vec::new();
    let mut at = k;
    let mut braces = false;
    loop {
        match &toks.get(at)?.tok {
            Tok::Str(s) if !braces => return Some((at + 1, s.clone(), bound)),
            Tok::Punct('{') => braces = true,
            // A list with no `from` after it exports the file's own names.
            Tok::Punct('}') if matches!(toks.get(at + 1).map(|t| &t.tok), Some(Tok::Name(n)) if n == "from") => {
                braces = false
            }
            Tok::Punct(';') => return None,
            Tok::Name(n) if n == "from" && !braces => {}
            Tok::Name(n) if n == "as" => {}
            Tok::Name(n) => {
                let renamed =
                    matches!(toks.get(at + 1).map(|t| &t.tok), Some(Tok::Name(a)) if a == "as");
                if braces {
                    let local = if renamed {
                        at += 2;
                        match &toks.get(at)?.tok {
                            Tok::Name(l) => l.clone(),
                            _ => return None,
                        }
                    } else {
                        n.clone()
                    };
                    bound.push((local, Some(n.clone())));
                } else if !renamed {
                    // A default import, or the name after `* as`.
                    bound.push((n.clone(), None));
                }
            }
            Tok::Punct('*' | ',') => {}
            _ => return None,
        }
        at += 1;
    }
}

/// Local names, each bound to an interface of the API or (None) to all of
/// it.
type Bound = Vec<(String, Option<String>)>;

/// The tokens of `text`, and what its comments and names break: a source
/// map, an escape in a name.
fn lex(text: &str) -> Result<(Vec<Token>, Vec<String>), String> {
    let c: Vec<char> = text.chars().collect();
    let mut toks: Vec<Token> = Vec::new();
    let mut said = Vec::new();
    let mut line = 1;
    let mut i = 0;
    // For each open `{`: whether it opened a template's `${`.
    let mut braces: Vec<bool> = Vec::new();
    // For each open `(`: whether it opened the head of an `if`, `for`,
    // `while` or `with`, after whose `)` a `/` starts a regular expression.
    let mut parens: Vec<bool> = Vec::new();
    let mut head_closed = false;
    if c.starts_with(&['#', '!']) {
        while i < c.len() && !ends_line(c[i]) {
            i += 1;
        }
    }
    let at = |i: usize| c.get(i).copied();
    while i < c.len() {
        let ch = c[i];
        let start = line;
        match ch {
            _ if ends_line(ch) => {
                if !(ch == '\r' && at(i + 1) == Some('\n')) {
                    line += 1;
                }
                i += 1;
            }
            _ if ch.is_whitespace() => i += 1,
            '/' if at(i + 1) == Some('/') => {
                let from = i;
                while i < c.len() && !ends_line(c[i]) {
                    i += 1;
                }
                if is_map(&c[from..i]) {
                    said.push(format!("line {start}: a source map"));
                }
            }
            '/' if at(i + 1) == Some('*') => {
                let from = i;
                i += 2;
                loop {
                    match at(i) {
                        None => return Err(format!("line {start}: a comment not closed")),
                        Some('*') if at(i + 1) == Some('/') => break,
                        Some('\n') => line += 1,
                        _ => {}
                    }
                    i += 1;
                }
                i += 2;
                if is_map(&c[from..i]) {
                    said.push(format!("line {start}: a source map"));
                }
            }
            '/' if slash(&toks, head_closed, start)? => {
                i += 1;
                let mut class = false;
                loop {
                    match at(i) {
                        None => {
                            return Err(format!("line {start}: a regular expression not closed"))
                        }
                        Some(e) if ends_line(e) => {
                            return Err(format!("line {start}: a regular expression not closed"))
                        }
                        Some('\\') => i += 1,
                        Some('[') => class = true,
                        Some(']') => class = false,
                        Some('/') if !class => break,
                        _ => {}
                    }
                    i += 1;
                }
                i += 1;
                while at(i).is_some_and(is_name_char) {
                    i += 1;
                }
                toks.push(Token {
                    tok: Tok::Value,
                    line: start,
                });
            }
            '\'' | '"' => {
                i += 1;
                let mut s = String::new();
                loop {
                    match at(i) {
                        None | Some('\n') => {
                            return Err(format!("line {start}: a string not closed"))
                        }
                        Some('\\') => {
                            i += 1;
                            match at(i) {
                                None => return Err(format!("line {start}: a string not closed")),
                                Some('\n') => line += 1,
                                Some(e) => s.push(e),
                            }
                        }
                        Some(q) if q == ch => break,
                        Some(o) => s.push(o),
                    }
                    i += 1;
                }
                i += 1;
                toks.push(Token {
                    tok: Tok::Str(s),
                    line: start,
                });
            }
            '`' => {
                let (next, tok) = template(&c, i + 1, &mut line, &mut braces)?;
                i = next;
                toks.push(Token { tok, line: start });
            }
            '{' => {
                braces.push(false);
                i += 1;
                toks.push(Token {
                    tok: Tok::Punct('{'),
                    line: start,
                });
            }
            '}' => match braces.pop() {
                Some(true) => {
                    let (next, tok) = template(&c, i + 1, &mut line, &mut braces)?;
                    i = next;
                    toks.push(Token { tok, line: start });
                }
                Some(false) => {
                    i += 1;
                    toks.push(Token {
                        tok: Tok::Punct('}'),
                        line: start,
                    });
                }
                None => return Err(format!("line {start}: a }} with no {{")),
            },
            _ if ch.is_ascii_digit()
                || (ch == '.' && at(i + 1).is_some_and(|d| d.is_ascii_digit())) =>
            {
                i += 1;
                while at(i).is_some_and(|d| is_name_char(d) || d == '.') {
                    i += 1;
                }
                toks.push(Token {
                    tok: Tok::Value,
                    line: start,
                });
            }
            _ if is_name_char(ch) || ch == '#' || ch == '\\' => {
                let from = i;
                i += 1;
                while at(i).is_some_and(|d| is_name_char(d) || d == '\\') {
                    i += 1;
                }
                let n: String = c[from..i].iter().collect();
                if n.contains('\\') {
                    said.push(format!(
                        "line {start}: an escape in a name, which could spell any name"
                    ));
                }
                toks.push(Token {
                    tok: Tok::Name(n),
                    line: start,
                });
            }
            '+' | '-' if at(i + 1) == Some(ch) => {
                if ch == '-' && at(i + 2) == Some('>') {
                    said.push(format!(
                        "line {start}: -->, which a classic script reads as a comment"
                    ));
                }
                i += 2;
                toks.push(Token {
                    tok: Tok::Step,
                    line: start,
                });
            }
            _ => {
                if ch == '<' && c[i + 1..].starts_with(&['!', '-', '-']) {
                    said.push(format!(
                        "line {start}: <!--, which a classic script reads as a comment"
                    ));
                }
                match ch {
                    '(' => parens.push(opens_head(&toks)),
                    ')' => {
                        head_closed = parens
                            .pop()
                            .ok_or_else(|| format!("line {start}: a ) with no ("))?
                    }
                    _ => {}
                }
                i += 1;
                toks.push(Token {
                    tok: Tok::Punct(ch),
                    line: start,
                });
            }
        }
    }
    if !braces.is_empty() {
        return Err(format!("line {line}: a {{ not closed"));
    }
    if !parens.is_empty() {
        return Err(format!("line {line}: a ( not closed"));
    }
    Ok((toks, said))
}

/// A template's text from `i`, to its closing backtick or into a `${`,
/// which `braces` then holds open. Where the lexer goes on, and the token:
/// a value, or a head where a `${` follows.
fn template(
    c: &[char],
    mut i: usize,
    line: &mut usize,
    braces: &mut Vec<bool>,
) -> Result<(usize, Tok), String> {
    let start = *line;
    loop {
        match c.get(i) {
            None => return Err(format!("line {start}: a template not closed")),
            Some('\\') => i += 1,
            Some('`') => return Ok((i + 1, Tok::Value)),
            Some('$') if c.get(i + 1) == Some(&'{') => {
                braces.push(true);
                return Ok((i + 2, Tok::Head));
            }
            Some('\n') => *line += 1,
            _ => {}
        }
        i += 1;
    }
}

/// A line terminator of JavaScript, which ends a line comment.
fn ends_line(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$' || !c.is_ascii()
}

/// Whether a `/` after `toks` starts a regular expression rather than
/// divides; `head_closed`: whether the last `)` closed a statement's head.
/// Err where what comes before it cannot tell, since a wrong reading could
/// hide code in what it takes for a string or a pattern.
fn slash(toks: &[Token], head_closed: bool, line: usize) -> Result<bool, String> {
    let unsure = |after: &str| {
        Err(format!(
            "line {line}: a / after {after}, which could divide or start a regular expression"
        ))
    };
    let Some(last) = toks.last() else {
        return Ok(true);
    };
    match &last.tok {
        Tok::Punct(')') => Ok(head_closed),
        Tok::Punct(']') => Ok(false),
        Tok::Punct('}') => unsure("}"),
        Tok::Punct(_) | Tok::Head => Ok(true),
        Tok::Step | Tok::Str(_) | Tok::Value => Ok(false),
        Tok::Name(_) if is_prop(toks, toks.len() - 1) => Ok(false),
        Tok::Name(n) if EITHER.contains(&n.as_str()) => unsure(n),
        Tok::Name(n) => Ok(BEFORE_REGEX.contains(&n.as_str())),
    }
}

/// Whether the token at `k` is a property's name: after a `.` that is not
/// a spread's.
fn is_prop(toks: &[Token], k: usize) -> bool {
    let punct = |k: usize| toks.get(k).is_some_and(|t| t.tok == Tok::Punct('.'));
    k > 0 && punct(k - 1) && !(k > 1 && punct(k - 2))
}

/// Whether a `(` after `toks` opens the head of an `if`, `for`, `while`
/// or `with` (`for await` among them).
fn opens_head(toks: &[Token]) -> bool {
    let n = toks.len();
    let name = |k: usize| match toks.get(k).map(|t| &t.tok) {
        Some(Tok::Name(w)) if !is_prop(toks, k) => Some(w.as_str()),
        _ => None,
    };
    match n.checked_sub(1).and_then(name) {
        Some("if" | "for" | "while" | "with") => true,
        Some("await") => n.checked_sub(2).and_then(name) == Some("for"),
        _ => false,
    }
}

/// A comment that names a source map.
fn is_map(comment: &[char]) -> bool {
    let s: String = comment.iter().collect();
    let body = s.trim_start_matches(['/', '*']);
    (body.starts_with('#') || body.starts_with('@'))
        && body[1..].trim_start().starts_with("sourceMappingURL=")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn specs(f: &Facts) -> Vec<&str> {
        f.imports.iter().map(|i| i.spec.as_str()).collect()
    }

    fn uses(f: &Facts) -> Vec<(Option<&str>, Option<&str>)> {
        f.uses
            .iter()
            .map(|u| (u.interface.as_deref(), u.function.as_deref()))
            .collect()
    }

    #[test]
    fn each_form_of_import_and_reexport_is_read() {
        let f = read(
            "import \"./side.js\";\n\
             import a from './a.js';\n\
             import * as b from \"./b.js\";\n\
             import { c, d as e } from \"./c.js\";\n\
             import f, { g } from \"./f.js\";\n\
             export { h } from \"./h.js\";\n\
             export * from \"./i.js\";\n\
             export * as j from \"./j.js\";\n\
             const k = await import(\"./k.js\");\n\
             import.meta.url;\n\
             export const l = 1;\n\
             export { l as m };\n",
        )
        .unwrap();
        assert_eq!(
            specs(&f),
            [
                "./side.js",
                "./a.js",
                "./b.js",
                "./c.js",
                "./f.js",
                "./h.js",
                "./i.js",
                "./j.js",
                "./k.js"
            ]
        );
        assert_eq!(f.imports[8].line, 9);
        assert!(f.refusals.is_empty(), "{:?}", f.refusals);
    }

    /// A list with no `from` after it exports the file's own names, so the
    /// next statement's module is not taken for its.
    #[test]
    fn an_export_list_of_own_names_imports_nothing() {
        let f = read("export { a, b as c }\nimport \"./x.js\";\nexport { d };\n").unwrap();
        assert_eq!(specs(&f), ["./x.js"]);
    }

    #[test]
    fn what_is_not_code_holds_no_import() {
        let f = read(
            "// import x from \"./comment.js\";\n\
             /* import y from \"./block.js\"; */\n\
             const s = \"import z from './string.js'\";\n\
             const t = `import ${\"w\"} from './template.js' ${ {a: 1}.a }`;\n\
             const r = /import v from '.\\/regex.js'[/]/g;\n\
             const q = 4 / 2 / 1;\n\
             obj.import(\"./prop.js\");\n",
        )
        .unwrap();
        assert!(f.imports.is_empty(), "{:?}", f.imports);
        assert!(f.refusals.is_empty(), "{:?}", f.refusals);
    }

    #[test]
    fn a_computed_dynamic_import_is_refused() {
        let f = read("const n = \"./x.js\";\nawait import(n);\n").unwrap();
        assert_eq!(
            f.refusals,
            ["line 2: an import() of a computed name, which vetting cannot follow"]
        );
        let f = read("await import(\"./a\" + n);\n").unwrap();
        assert_eq!(f.refusals.len(), 1, "{:?}", f.refusals);
    }

    #[test]
    fn eval_and_function_are_refused_as_any_name_and_text_is_not() {
        for (code, why) in [
            ("eval(\"1\");", "line 1: eval"),
            ("(0, eval)(\"1\");", "line 1: eval"),
            (
                "new Function(\"return 1\");",
                "line 1: the Function constructor",
            ),
            (
                "Function(\"return 1\")();",
                "line 1: the Function constructor",
            ),
            (
                "const F = new Function;",
                "line 1: the Function constructor",
            ),
            ("obj.eval(1);", "line 1: eval"),
            ("a?.eval;", "line 1: eval"),
            ("obj.Function(1);", "line 1: the Function constructor"),
            (
                "Function.prototype.call;",
                "line 1: the Function constructor",
            ),
        ] {
            assert_eq!(read(code).unwrap().refusals, [why], "{code}");
        }
        for code in [
            "const s = \"eval(1)\";",
            "const evaluate = 1;",
            "class A { constructor() {} }",
            "const c = a.constructor;",
        ] {
            assert!(read(code).unwrap().refusals.is_empty(), "{code}");
        }
    }

    #[test]
    fn an_escaped_name_is_refused_as_it_could_spell_eval() {
        let f = read("\\u0065val(\"1\");").unwrap();
        assert_eq!(
            f.refusals,
            ["line 1: an escape in a name, which could spell any name"]
        );
    }

    #[test]
    fn a_source_map_is_refused() {
        for code in [
            "x();\n//# sourceMappingURL=main.js.map\n",
            "x();\n//@ sourceMappingURL=data:application/json;base64,e30=\n",
            "x();\n/*# sourceMappingURL=main.js.map */\n",
        ] {
            assert_eq!(
                read(code).unwrap().refusals,
                ["line 2: a source map"],
                "{code}"
            );
        }
    }

    #[test]
    fn a_file_the_lexer_cannot_read_is_an_error() {
        for code in [
            "const s = \"open;\n",
            "/* never closed",
            "const t = `open",
            "const r = /open\n/;",
            "f(}",
            "f({",
            "const t = `${ {a: 1 }`;",
        ] {
            assert!(read(code).is_err(), "{code}");
        }
    }

    #[test]
    fn named_imports_of_tehas_give_their_functions() {
        let f = read(
            "import { fs, log as say, model } from \"tehas\";\n\
             const b = fs.read(\"/feed/host.json\");\n\
             fs.write(\"/out/x\", b);\n\
             say(\"done\");\n\
             const g = model;\n\
             obj.fs.list(\"/x\");\n",
        )
        .unwrap();
        assert_eq!(specs(&f), ["tehas"]);
        assert_eq!(
            uses(&f),
            [
                (Some("fs"), Some("read")),
                (Some("fs"), Some("write")),
                (Some("log"), None),
                (Some("model"), None),
            ]
        );
    }

    #[test]
    fn a_namespace_of_tehas_gives_its_members_or_everything() {
        let f = read(
            "import * as t from \"tehas\";\n\
             t.model.chat({});\n\
             t.wasm.load(\"x\");\n\
             const run = t.run;\n",
        )
        .unwrap();
        assert_eq!(
            uses(&f),
            [
                (Some("model"), Some("chat")),
                (Some("run"), None),
                (Some("wasm"), Some("load")),
            ]
        );
        let f = read("import t from \"tehas\";\nkeep(t);\n").unwrap();
        assert_eq!(uses(&f), [(None, None)]);
        let f = read("export * from \"tehas\";\n").unwrap();
        assert_eq!(uses(&f), [(None, None)]);
        let f = read("export { git } from \"tehas\";\n").unwrap();
        assert_eq!(uses(&f), [(None, None)]);
    }

    #[test]
    fn spread_and_division_after_a_name_are_read_as_code() {
        let f = read(
            "import { fs } from \"tehas\";\n\
             const all = [...fs.list(\"/out\", true)];\n\
             const half = all.length / 2 / 1;\n",
        )
        .unwrap();
        assert_eq!(uses(&f), [(Some("fs"), Some("list"))]);
        assert!(f.refusals.is_empty(), "{:?}", f.refusals);
    }

    /// A `/` after a closing bracket divides, and after `return` starts a
    /// regular expression: read the other way, the quote in each would open
    /// a string that never closes.
    #[test]
    fn a_slash_is_read_by_what_comes_before_it() {
        for code in [
            "const r = f(a) / 2 + g('/');\n",
            "const r = x[0] / 2 + g('/');\n",
            "function f() { return /a'b/.test(\"a'b\"); }\n",
        ] {
            let f = read(code);
            assert!(
                f.as_ref().is_ok_and(|f| f.refusals.is_empty()),
                "{code}: {f:?}"
            );
        }
    }

    fn refused(code: &str) -> bool {
        read(code).map_or(true, |f| !f.refusals.is_empty())
    }

    /// A `/` read the wrong way, as a regular expression or a division,
    /// could hide `eval`, an `import()` or a use of `tehas` in what the
    /// lexer takes for a string or a pattern. Each of these hides one so.
    #[test]
    fn a_slash_that_could_hide_code_is_refused() {
        for code in [
            "let of = 2;\nlet y = of / 1; eval(\"1\"); let z = y / 1;\n",
            "if (a) {}\n/\"/.test(b); eval(c) //\"\n",
            "if (a) /\"/.test(b); eval(c) //\"\n",
            "import t from 'tehas';\nif (a) {}\n/'/.test(b); t.git.head(); import(x) //'\n",
            "let a = 1;\na++ / 1; eval(x); let z = a / 1;\n",
            "export default /\"/; eval(x) //\"\n",
            "for (;;) { break\n/\"/.test(b); eval(x) //\"\n}\n",
            "while (a) /\"/.test(b); eval(x) //\"\n",
            "let yield_ = 1, await_ = 2;\nfunction* g() { yield /\"/; eval(x) //\"\n}\n",
        ] {
            assert!(refused(code), "{code}: {:?}", read(code));
        }
    }

    /// Where what comes before a `/` settles it, the file is read.
    #[test]
    fn a_slash_settled_by_what_comes_before_it_is_read() {
        for code in [
            "const r = a.of / 2 + b.return / 2 + c.in / 2;\n",
            "for (const x of [1]) { y(x / 2); }\n",
            "if (a) /re/.test(b);\n",
            "let a = 1;\na++ / 2;\nconst b = a + +/1/.source;\n",
            "const t = `${a}` / 2;\n",
            "x = typeof /re/;\n",
        ] {
            let f = read(code);
            assert!(
                f.as_ref().is_ok_and(|f| f.refusals.is_empty()),
                "{code}: {f:?}"
            );
        }
    }

    #[test]
    fn a_hashbang_and_private_names_are_read() {
        let f =
            read("#!/usr/bin/env node\nclass A { #x = 1; m() { return this.#x / 2; } }\n").unwrap();
        assert!(f.refusals.is_empty(), "{:?}", f.refusals);
    }

    fn uses_git_push(code: &str) -> bool {
        read(code).is_ok_and(|f| {
            f.uses.contains(&Use {
                interface: Some("git".into()),
                function: Some("push".into()),
            })
        })
    }

    /// After a template's `${`, or a middle part's `}...${`, a `/` starts
    /// a regular expression: read as a division, the quote in it would hide
    /// `eval`, an `import()` and a use of `tehas` in what the lexer takes
    /// for a string.
    #[test]
    fn a_slash_after_a_template_head_starts_a_regular_expression() {
        let hid = "import * as t from \"tehas\";\nlet x = `${/'/.source}`; t.git.push(); await import(n); let z = '}`'//'\n";
        assert!(uses_git_push(hid), "{:?}", read(hid));
        assert!(refused(hid), "{:?}", read(hid));
        for code in [
            "let x = `${/'/.source}`; eval(y); let z = '}`'//'\n",
            "let x = `${a}${/'/.source}`; eval(y); let z = '}`'//'\n",
            "let x = `a${b}c${/'/.source}`; eval(y); let z = '}`'//'\n",
        ] {
            assert!(
                read(code).is_ok_and(|f| f.refusals.iter().any(|r| r.ends_with(": eval"))),
                "{code}: {:?}",
                read(code)
            );
        }
    }

    /// A line comment ends at every line terminator of JavaScript: a line
    /// feed, a carriage return, U+2028 and U+2029, and so does a hashbang.
    #[test]
    fn every_line_terminator_ends_a_line_comment() {
        for code in [
            "let x = 1;\n// a\reval(y);\n",
            "let x = 1;\n// a\u{2028}eval(y);\n",
            "let x = 1;\n// a\u{2029}eval(y);\n",
            "#!/usr/bin/env node\reval(y);\n",
        ] {
            assert!(
                read(code).is_ok_and(|f| f.refusals.iter().any(|r| r.ends_with(": eval"))),
                "{code:?}: {:?}",
                read(code)
            );
        }
        let code =
            "import * as t from \"tehas\";\n// a\rt.git.push(); import(n); Function(\"x\")\n";
        assert!(uses_git_push(code), "{:?}", read(code));
        let f = read(code).unwrap();
        assert_eq!(f.refusals.len(), 2, "{:?}", f.refusals);
    }

    /// `eval` and `Function` are refused as any name, a property's among
    /// them, and so is a call of `.constructor`, which reaches the
    /// Function constructor from any function.
    #[test]
    fn eval_function_and_constructor_are_refused_by_any_spelling_a_lexer_sees() {
        for code in [
            "globalThis.eval(\"1\");",
            "window.Function(\"return 1\")();",
            "const F = Function; F(\"return 1\")();",
            "(()=>{}).constructor(\"return 1\")();",
            "a?.constructor(\"return 1\")();",
        ] {
            assert!(refused(code), "{code}: {:?}", read(code));
        }
    }

    /// A dynamic import of `tehas` hands the whole API to the code, as a
    /// namespace import passed on would.
    #[test]
    fn a_dynamic_import_of_tehas_is_a_use_of_the_whole_api() {
        let f = read("const t = await import(\"tehas\");\nt.git.head();\n").unwrap();
        assert_eq!(uses(&f), [(None, None)]);
    }

    /// A classic script reads `<!--` and a line's leading `-->` as
    /// comments, which a module does not: either in code is refused.
    #[test]
    fn an_html_like_comment_in_code_is_refused() {
        for code in [
            "x = 1 <!-- `\neval(y)\n// `\n",
            "x = 1;\n--> `\neval(y)\n// `\n",
        ] {
            assert!(refused(code), "{code}: {:?}", read(code));
        }
    }
}
