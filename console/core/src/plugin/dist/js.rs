//! What vetting reads of one JavaScript file of a plugin's `dist/`, without
//! running it (plugin spec 2.0.0, part 3): the modules it imports, what it
//! uses of the `tehas` API, and the spellings it refuses. The file is parsed
//! as a module by oxc, an ECMAScript parser, and any parse error refuses
//! it; the tree is then walked for `eval`, `Function` and `constructor` as
//! any name, property or string, an `import()` of anything but a string,
//! an HTML-like comment and a source map. A vetting aid: what a parse
//! cannot see (a property computed at run time, a string timer) is left to
//! the run's grants, the gate's content security policy and the frame's
//! sandbox, which are the boundary.

use oxc_allocator::Allocator;
use oxc_ast::ast::{
    BindingIdentifier, ExportAllDeclaration, ExportFromDeclaration, ExportSpecifier, Expression,
    IdentifierName, IdentifierReference, ImportDeclaration, ImportDeclarationSpecifier,
    ImportExpression, LabelIdentifier, MemberExpression, MethodDefinition, MethodDefinitionKind,
    RegExpLiteral, StringLiteral, TemplateElement, TemplateLiteral, WithStatement,
};
use oxc_ast_visit::{walk, Visit};
use oxc_parser::Parser;
use oxc_semantic::SemanticBuilder;
use oxc_span::{GetSpan, SourceType, Span};
use std::collections::{BTreeSet, HashSet};

/// One module a file imports, as written, and its line, and what the
/// import binds: `named` the names it takes, `default` where it binds the
/// module's default export and `namespace` where it binds the whole
/// module. A bare `import "x"` binds none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Import {
    pub spec: String,
    pub line: usize,
    pub named: Vec<String>,
    pub default: bool,
    pub namespace: bool,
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

/// The names that reach code built from a string.
const REFUSED: [(&str, &str); 3] = [
    ("eval", "eval"),
    ("Function", "the Function constructor"),
    (
        "constructor",
        "constructor, which can reach the Function constructor",
    ),
];

/// Read `text`, the plugin's own code, as a module. Err: it does not
/// parse, with the line and why.
pub fn read(text: &str) -> Result<Facts, String> {
    read_as(text, SourceType::mjs(), false, &REFUSED)
}

/// Read `text`, a file of the plugin's view, as [`read`] reads it, and
/// again as a classic script, which a view's module can load with a
/// `<script src>` at run time. A `/` after `await` starts a pattern in a
/// module and divides in a script, so code one read takes for a pattern
/// the other reads as code: each refusal, import and use of either read
/// is held. A file that does not parse as a script runs as none.
pub fn read_view(text: &str) -> Result<Facts, String> {
    let mut facts = read(text)?;
    let Ok(classic) = read_as(text, SourceType::script(), false, &REFUSED) else {
        return Ok(facts);
    };
    for r in classic.refusals {
        if !facts.refusals.contains(&r) {
            facts.refusals.push(r);
        }
    }
    for i in classic.imports {
        if !facts.imports.contains(&i) {
            facts.imports.push(i);
        }
    }
    facts.uses.extend(classic.uses);
    Ok(facts)
}

/// Read `text`, a file of a library the manifest lists: its imports as
/// written and its uses of `tehas` as the plugin's own code, an `import()`
/// of a computed name refused, and `eval`, `Function` and `constructor`
/// refused as any name, property or string, as in the plugin's own code,
/// for code built from a string can import what no import shows; the other
/// readable-code rules (no HTML-like comment, no `with`, no source map)
/// are left to the library's upstream. Read as a module, or as a classic
/// script where it is not one. Err: it parses as neither.
pub fn read_library(text: &str) -> Result<Facts, String> {
    library_with(text, &REFUSED)
}

/// Read `text`, a reviewed library's file (dist.rs, `REVIEWED`), as
/// [`read_library`] reads a library, with `Function` and `constructor`
/// let through: `eval`, its imports and its uses of `tehas` are held as
/// in any library.
pub fn read_reviewed(text: &str) -> Result<Facts, String> {
    library_with(text, &REFUSED[..1])
}

type Refused = &'static [(&'static str, &'static str)];

fn library_with(text: &str, refused: Refused) -> Result<Facts, String> {
    read_as(text, SourceType::mjs(), true, refused)
        .or_else(|first| read_as(text, SourceType::script(), true, refused).map_err(|_| first))
}

fn read_as(text: &str, kind: SourceType, library: bool, refused: Refused) -> Result<Facts, String> {
    let alloc = Allocator::default();
    let parsed = Parser::new(&alloc, text, kind).parse();
    if let Some(error) = parsed.diagnostics.first() {
        let at = error.labels.first().map_or(0, |l| l.offset());
        return Err(format!(
            "line {}: {}",
            line_of(text, at),
            super::super::shown(&error.message, false)
        ));
    }
    if parsed.fatal_error {
        return Err("line 1: the parser stopped".to_string());
    }
    let program = &parsed.program;
    // The early errors of strict code (a legacy octal, a parameter named
    // twice, `delete` of a name), which the parser leaves to this pass and
    // the engine raises before it runs the module.
    let checked = SemanticBuilder::new()
        .with_check_syntax_error(true)
        .build(program);
    if let Some(error) = checked.diagnostics.errors().next() {
        let at = error.labels.first().map_or(0, |l| l.offset());
        return Err(format!(
            "line {}: {}",
            line_of(text, at),
            super::super::shown(&error.message, false)
        ));
    }
    let mut walker = Walker {
        text,
        library,
        refused,
        facts: Facts::default(),
        bound: Vec::new(),
        passed: HashSet::new(),
        class_keys: HashSet::new(),
        inert: program.comments.iter().map(|c| c.span).collect(),
    };
    for c in program.comments.iter().filter(|_| !library) {
        if is_map(c.span.source_text(text)) {
            let line = line_of(text, c.span.start);
            walker
                .facts
                .refusals
                .push(format!("line {line}: a source map"));
        }
    }
    if let Some(h) = &program.hashbang {
        walker.inert.push(h.span);
    }
    // Imports are hoisted: their bindings hold from the file's first line.
    for stmt in &program.body {
        if let oxc_ast::ast::Statement::ImportDeclaration(d) = stmt {
            if d.source.value.as_str() == Some(TEHAS) {
                walker.bind(d);
            }
        }
    }
    walker.visit_program(program);
    if !library {
        walker.html_comments();
    }
    Ok(walker.facts)
}

struct Walker<'s> {
    text: &'s str,
    /// A listed library's file, held to the import and `tehas` rules and
    /// to no `eval`, `Function` or `constructor` only.
    library: bool,
    /// The names refused, each with why: all of [`REFUSED`], or `eval`
    /// alone in a reviewed library.
    refused: Refused,
    facts: Facts,
    /// Each local name of the tehas API: an interface, or (None) the whole
    /// API, as a namespace or a default import binds it.
    bound: Vec<(String, Option<String>)>,
    /// Where a bound name starts a chain of members already read as a use.
    passed: HashSet<u32>,
    /// Where the key of a class's constructor starts.
    class_keys: HashSet<u32>,
    /// Text that is not code: comments, strings, templates' text, patterns.
    inert: Vec<Span>,
}

impl Walker<'_> {
    fn line(&self, at: u32) -> usize {
        line_of(self.text, at)
    }

    fn refuse(&mut self, at: u32, why: String) {
        let line = self.line(at);
        self.facts.refusals.push(format!("line {line}: {why}"));
    }

    fn bind(&mut self, d: &ImportDeclaration) {
        for s in d.specifiers.iter().flatten() {
            let b = match s {
                ImportDeclarationSpecifier::ImportSpecifier(s) => (
                    s.local.name.to_string(),
                    Some(s.imported.name().to_string()),
                ),
                ImportDeclarationSpecifier::ImportDefaultSpecifier(s) => {
                    (s.local.name.to_string(), None)
                }
                ImportDeclarationSpecifier::ImportNamespaceSpecifier(s) => {
                    (s.local.name.to_string(), None)
                }
            };
            self.bound.push(b);
        }
    }

    fn import(
        &mut self,
        spec: &StringLiteral,
        at: u32,
        named: Vec<String>,
        default: bool,
        namespace: bool,
    ) {
        let spec = spec.value.display().to_string();
        let line = self.line(at);
        self.facts.imports.push(Import {
            spec,
            line,
            named,
            default,
            namespace,
        });
    }

    fn whole_api(&mut self) {
        self.facts.uses.insert(Use {
            interface: None,
            function: None,
        });
    }

    /// A name refused in any place it is written, in a listed library as
    /// in the plugin's own code.
    fn name(&mut self, name: &str, at: u32) {
        if let Some((_, why)) = self.refused.iter().find(|(n, _)| *n == name) {
            self.refuse(at, why.to_string());
        }
    }

    /// `<!--` and `-->` in code, which a classic script reads as comments
    /// and a module does not.
    fn html_comments(&mut self) {
        for mark in ["<!--", "-->"] {
            let mut from = 0;
            while let Some(i) = self.text[from..].find(mark) {
                let at = u32::try_from(from + i).unwrap_or(u32::MAX);
                from += i + mark.len();
                if !self.inert.iter().any(|s| s.start <= at && at < s.end) {
                    self.refuse(
                        at,
                        format!("{mark}, which a classic script reads as a comment"),
                    );
                }
            }
        }
    }
}

/// The bound name a chain of static members starts from, and the members'
/// names from it outward.
fn chain<'a, 'b>(
    m: &'b MemberExpression<'a>,
) -> Option<(&'b IdentifierReference<'a>, Vec<String>)> {
    let mut names = Vec::new();
    let MemberExpression::StaticMemberExpression(s) = m else {
        return None;
    };
    names.push(s.property.name.to_string());
    let mut at = s.object.without_parentheses();
    loop {
        match at {
            Expression::Identifier(id) => {
                names.reverse();
                return Some((id, names));
            }
            Expression::StaticMemberExpression(s) => {
                names.push(s.property.name.to_string());
                at = s.object.without_parentheses();
            }
            _ => return None,
        }
    }
}

impl<'a> Visit<'a> for Walker<'_> {
    fn visit_with_statement(&mut self, it: &WithStatement<'a>) {
        if !self.library {
            self.refuse(
                it.span.start,
                "a with statement, which a module may not hold".to_string(),
            );
        }
        walk::walk_with_statement(self, it);
    }

    fn visit_import_declaration(&mut self, it: &ImportDeclaration<'a>) {
        let mut named = Vec::new();
        let (mut default, mut namespace) = (false, false);
        for s in it.specifiers.iter().flatten() {
            match s {
                ImportDeclarationSpecifier::ImportSpecifier(s) => {
                    named.push(s.imported.name().to_string());
                }
                ImportDeclarationSpecifier::ImportDefaultSpecifier(_) => default = true,
                ImportDeclarationSpecifier::ImportNamespaceSpecifier(_) => namespace = true,
            }
        }
        self.import(&it.source, it.span.start, named, default, namespace);
        walk::walk_import_declaration(self, it);
    }

    fn visit_export_all_declaration(&mut self, it: &ExportAllDeclaration<'a>) {
        self.import(&it.source, it.span.start, Vec::new(), false, true);
        if it.source.value.as_str() == Some(TEHAS) {
            self.whole_api();
        }
        walk::walk_export_all_declaration(self, it);
    }

    fn visit_export_from_declaration(&mut self, it: &ExportFromDeclaration<'a>) {
        let named: Vec<String> = it
            .specifiers
            .iter()
            .map(|s: &ExportSpecifier<'a>| s.local.name().to_string())
            .collect();
        self.import(&it.source, it.span.start, named, false, false);
        if it.source.value.as_str() == Some(TEHAS) {
            self.whole_api();
        }
        walk::walk_export_from_declaration(self, it);
    }

    fn visit_import_expression(&mut self, it: &ImportExpression<'a>) {
        match &it.source {
            Expression::StringLiteral(s) => {
                self.import(s, it.span.start, Vec::new(), false, false);
                if s.value.as_str() == Some(TEHAS) {
                    self.whole_api();
                }
            }
            _ => self.refuse(
                it.span.start,
                "an import() of a computed name, which vetting cannot follow".to_string(),
            ),
        }
        walk::walk_import_expression(self, it);
    }

    fn visit_member_expression(&mut self, it: &MemberExpression<'a>) {
        if let Some((root, names)) = chain(it) {
            let target = self
                .bound
                .iter()
                .find(|(local, _)| root.name.as_str() == local)
                .map(|(_, t)| t.clone());
            if let Some(target) = target {
                if self.passed.insert(root.span.start) {
                    let u = match target {
                        Some(interface) => Use {
                            interface: Some(interface),
                            function: names.first().cloned(),
                        },
                        None => Use {
                            interface: names.first().cloned(),
                            function: names.get(1).cloned(),
                        },
                    };
                    self.facts.uses.insert(u);
                }
            }
        }
        walk::walk_member_expression(self, it);
    }

    fn visit_identifier_reference(&mut self, it: &IdentifierReference<'a>) {
        self.name(it.name.as_str(), it.span.start);
        if self.passed.contains(&it.span.start) {
            return;
        }
        let target = self
            .bound
            .iter()
            .find(|(local, _)| it.name.as_str() == local)
            .map(|(_, t)| t.clone());
        if let Some(interface) = target {
            self.facts.uses.insert(Use {
                interface,
                function: None,
            });
        }
    }

    fn visit_identifier_name(&mut self, it: &IdentifierName<'a>) {
        if !self.class_keys.contains(&it.span.start) {
            self.name(it.name.as_str(), it.span.start);
        }
    }

    fn visit_binding_identifier(&mut self, it: &BindingIdentifier<'a>) {
        self.name(it.name.as_str(), it.span.start);
    }

    fn visit_label_identifier(&mut self, it: &LabelIdentifier<'a>) {
        self.name(it.name.as_str(), it.span.start);
    }

    fn visit_method_definition(&mut self, it: &MethodDefinition<'a>) {
        if it.kind == MethodDefinitionKind::Constructor {
            self.class_keys.insert(it.key.span().start);
        }
        walk::walk_method_definition(self, it);
    }

    fn visit_string_literal(&mut self, it: &StringLiteral<'a>) {
        self.inert.push(it.span);
        if let Some(v) = it.value.as_str() {
            if self.refused.iter().any(|(n, _)| *n == v) {
                self.refuse(
                    it.span.start,
                    format!("a string that spells {v}, which a computed property reaches"),
                );
            }
        }
    }

    fn visit_template_literal(&mut self, it: &TemplateLiteral<'a>) {
        if let [only] = it.quasis.as_slice() {
            if let Some(v) = only.value.cooked.and_then(|c| c.as_str()) {
                if self.refused.iter().any(|(n, _)| *n == v) {
                    self.refuse(
                        it.span.start,
                        format!("a string that spells {v}, which a computed property reaches"),
                    );
                }
            }
        }
        walk::walk_template_literal(self, it);
    }

    fn visit_template_element(&mut self, it: &TemplateElement<'a>) {
        self.inert.push(it.span);
    }

    fn visit_reg_exp_literal(&mut self, it: &RegExpLiteral<'a>) {
        self.inert.push(it.span);
    }
}

/// The line of the byte at `at`, counting every line terminator of
/// JavaScript, a CR LF as one.
pub(super) fn line_of(text: &str, at: u32) -> usize {
    let before = text.get(..at as usize).unwrap_or(text);
    let mut line = 1;
    let mut after_cr = false;
    for c in before.chars() {
        match c {
            '\n' if after_cr => {}
            '\n' | '\r' | '\u{2028}' | '\u{2029}' => line += 1,
            _ => {}
        }
        after_cr = c == '\r';
    }
    line
}

/// A comment, with its marks, that names a source map.
fn is_map(comment: &str) -> bool {
    let body = comment.trim_start_matches(['/', '*']);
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
        let f = read("let a, b, d;\nexport { a, b as c }\nimport \"./x.js\";\nexport { d };\n")
            .unwrap();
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
            (
                "const c = a.constructor;",
                "line 1: constructor, which can reach the Function constructor",
            ),
            (
                "const { constructor: C } = a;",
                "line 1: constructor, which can reach the Function constructor",
            ),
            (
                "a[\"constructor\"];",
                "line 1: a string that spells constructor, which a computed property reaches",
            ),
            (
                "globalThis[`eval`];",
                "line 1: a string that spells eval, which a computed property reaches",
            ),
        ] {
            assert_eq!(read(code).unwrap().refusals, [why], "{code}");
        }
        for code in [
            "const s = \"eval(1)\";",
            "const evaluate = 1;",
            "class A { constructor() {} }",
        ] {
            assert!(read(code).unwrap().refusals.is_empty(), "{code}");
        }
    }

    /// The parser decodes an escape in a name, so `\u0065val` is `eval`.
    #[test]
    fn an_escaped_name_is_read_as_the_name_it_spells() {
        let f = read("\\u0065val(\"1\");").unwrap();
        assert_eq!(f.refusals, ["line 1: eval"]);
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

    /// A file is parsed as a module: what a module may not hold, as a
    /// `return` outside a function, is an error too.
    #[test]
    fn a_file_that_does_not_parse_as_a_module_is_an_error() {
        for code in [
            "const s = \"open;\n",
            "/* never closed",
            "const t = `open",
            "const r = /open\n/;",
            "f(}",
            "f({",
            "const t = `${ {a: 1 }`;",
            "return 1;",
            "<!-- a comment of a classic script\n",
        ] {
            assert!(read(code).is_err(), "{code}");
        }
    }

    /// A `with` statement, which no module may hold, is an error of the
    /// read: it changes what a name refers to.
    #[test]
    fn a_with_statement_is_refused() {
        assert_eq!(
            read("let a = 1;\nwith (a) { b(); }"),
            Err(r#"line 2: "\'with\' statements are not allowed""#.to_string())
        );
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

    /// A chain of members is read through parentheses and optional links;
    /// a computed member gives the whole API, as vetting cannot name it.
    #[test]
    fn a_member_chain_is_read_as_the_parser_reads_it() {
        let f = read(
            "import * as t from \"tehas\";\n\
             (t).model?.chat({});\n\
             t?.wasm.load(\"x\");\n",
        )
        .unwrap();
        assert_eq!(
            uses(&f),
            [(Some("model"), Some("chat")), (Some("wasm"), Some("load"))]
        );
        let f = read("import * as t from \"tehas\";\nt[\"model\"].chat({});\n").unwrap();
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

    /// A view's file is read as a module and as a classic script, which a
    /// view's module can load by a `<script src>`: what the module read
    /// takes for a pattern after `await` is a division and code in a
    /// script.
    #[test]
    fn a_view_file_is_read_as_a_module_and_as_a_script() {
        let code = "await /1; eval(\"globalThis.ran = 1\"); 1/g;\n";
        assert_eq!(read(code).map(|f| f.refusals), Ok(vec![]));
        assert_eq!(
            read_view(code).map(|f| f.refusals),
            Ok(vec!["line 1: eval".to_string()])
        );
        let code = "await /1; import(n); 1/g;\n";
        assert_eq!(
            read_view(code).map(|f| f.refusals),
            Ok(vec![
                "line 1: an import() of a computed name, which vetting cannot follow".to_string()
            ])
        );
        let module = "import { fs } from \"tehas\";\nexport const a = await /x/g;\n";
        assert_eq!(read_view(module), read(module));
    }

    /// The early errors of strict code, which the engine raises before it
    /// runs a module, are errors here too: a legacy octal number or escape,
    /// a parameter named twice, `delete` of a name, an assignment to
    /// `arguments`.
    #[test]
    fn a_strict_mode_early_error_is_an_error() {
        let read_ok = [
            "let a = 010;\n",
            "let a = \"\\01\";\n",
            "function f(a, a) {}\n",
            "let x = 1;\ndelete x;\n",
            "function f() { arguments = 1; }\n",
            "let yield = 1;\n",
        ]
        .into_iter()
        .filter(|code| read(code).is_ok())
        .collect::<Vec<_>>();
        assert!(read_ok.is_empty(), "read with no error: {read_ok:#?}");
    }

    /// The parser's words copy a name of the file: a refusal shows them
    /// quoted, every character that does not print escaped, and cut.
    #[test]
    fn a_parser_s_words_are_quoted_and_cut() {
        let name = format!("a\u{200d}\u{200c}{}", "b".repeat(3000));
        let mut got = Vec::new();
        for code in [
            format!("let {name} = 1;\nlet {name} = 2;\n"),
            format!("export {{ {name} }};\n"),
            format!("class C {{ #{name}; #{name}; }}\n"),
        ] {
            match read(&code) {
                Ok(_) => got.push(format!("read: {}", &code[..12])),
                Err(why) => got.extend(super::super::super::unruly(&why)),
            }
        }
        assert!(got.is_empty(), "{got:#?}");
    }
}
