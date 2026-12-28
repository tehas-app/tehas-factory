//! A plugin's driver as the one script the engine loads (plugin spec
//! 2.0.0, part 1, "One module per instance"): the entry and every file it
//! imports, joined into one source.
//!
//! Each file keeps a scope of its own: it becomes a function that runs once
//! and answers the file's exports, after the files it imports. Its code
//! stays as written; only its import and export statements change. The
//! joined source must mean what the files meant as modules, so what this
//! shape cannot carry is refused by name, never joined with another
//! meaning: files that import each other in a ring, an export that is
//! assigned after it is declared (importers would keep its first value), an
//! `import()`, `import.meta` and an `await` at a file's top.
//!
//! The joined source ends with the driver the engine calls. It hands back
//! the text `run` answered, and turns what the engine would die of without
//! a word into an error that says it: a throw that is no host error, a
//! promise, or an answer that is no text.

use std::collections::{BTreeMap, BTreeSet};

use oxc_allocator::Allocator;
use oxc_ast::ast::{
    ArrowFunctionExpression, AwaitExpression, BindingIdentifier, Declaration,
    ExportDefaultDeclarationKind, ForOfStatement, Function, ImportDeclaration,
    ImportDeclarationSpecifier, ImportExpression, ImportMeta, ModuleExportName, Statement,
};
use oxc_ast_visit::{walk, Visit};
use oxc_parser::Parser;
use oxc_semantic::{ScopeFlags, Scoping, SemanticBuilder};
use oxc_span::{GetSpan, SourceType, Span};

use super::js::{line_of, TEHAS};

/// The most files one entry may reach.
pub(crate) const FILES_MAX: usize = 256;

/// The prefix of every name the joining writes. A file that holds it
/// anywhere is refused, so no name of a plugin's is ever one of these.
const OWN: &str = "tehas$";

/// The interfaces of the `tehas` module that hold a function: `types`
/// holds none, so it is nothing at run time.
const INTERFACES: [&str; 6] = ["fs", "git", "log", "model", "run", "wasm"];

/// The entry's one export the operator calls.
const RUN: &str = "run";

/// Joins `entry` and the files it reaches into one source. `file` answers
/// the text of a path of `dist/`, or none. `package` and `version` name the
/// world (`tehas:plugin`, `2.0.0`). Err names the file and why.
pub fn link(
    entry: &str,
    package: &str,
    version: &str,
    file: &dyn Fn(&str) -> Option<String>,
) -> Result<String, String> {
    let mut linker = Linker {
        file,
        done: BTreeMap::new(),
        open: Vec::new(),
        tehas: BTreeSet::new(),
        scopes: String::new(),
    };
    let at = linker.module(entry)?;
    let module = &linker.done[entry];
    if !module.exports.contains(RUN) {
        return Err(format!("{entry}: it exports no {RUN}"));
    }
    let mut out = String::new();
    for i in &linker.tehas {
        out.push_str(&format!(
            "import * as {OWN}host_{i} from \"{package}/{i}@{version}\";\n"
        ));
    }
    out.push_str(&format!("const {OWN}freeze = Object.freeze;\n"));
    if !linker.tehas.is_empty() {
        out.push_str(HOST);
    }
    for i in &linker.tehas {
        out.push_str(&format!("const {OWN}api_{i} = {OWN}face({OWN}host_{i});\n"));
    }
    out.push_str(&linker.scopes);
    out.push_str(&DRIVER.replace("$RUN", &format!("{}.run", module_name(at))));
    Ok(out)
}

/// The `dist/` files the module at `entry` reaches through its imports,
/// by name, `file` answering the text of a path of `dist/` or none.
/// The one walk of the joiner answers them, so no other reader of
/// a plugin's JavaScript needs the rules of an import. Err names the
/// file and why; a file that does not answer, or a ring, or a file over
/// the bound, is Err.
pub fn reaches(entry: &str, file: &dyn Fn(&str) -> Option<String>) -> Result<Vec<String>, String> {
    let mut linker = Linker {
        file,
        done: BTreeMap::new(),
        open: Vec::new(),
        tehas: BTreeSet::new(),
        scopes: String::new(),
    };
    linker.module(entry)?;
    Ok(linker.done.into_keys().collect())
}

/// An interface of the host as the plugin's own code expects it. The engine
/// makes what a host call answers or throws with built-ins that are not the
/// ones the plugin's code sees, so `e instanceof Error`, which the published
/// types promise, would be false, and a list no `Array`. Each value is given
/// the plugin's own prototype in its place; none is copied.
const HOST: &str = r#"const tehas$face = (() => {
  const { entries, fromEntries, setPrototypeOf, prototype: plain } = Object;
  const { isView } = ArrayBuffer;
  const { isArray, prototype: list } = Array;
  const bytes = Uint8Array.prototype;
  const errors = { TypeError: TypeError.prototype, RangeError: RangeError.prototype };
  const other = Error.prototype;
  const own = (v) => {
    if (v === null || typeof v !== "object") return v;
    if (isView(v)) return setPrototypeOf(v, bytes);
    for (const key in v) own(v[key]);
    return setPrototypeOf(v, isArray(v) ? list : plain);
  };
  const thrown = (e) => {
    if (e === null || typeof e !== "object") return e;
    own(e.payload);
    return setPrototypeOf(e, errors[e.constructor?.name] ?? other);
  };
  const call = (f) => (...args) => {
    try {
      return own(f(...args));
    } catch (e) {
      throw thrown(e);
    }
  };
  return (face) =>
    tehas$freeze(setPrototypeOf(fromEntries(entries(face).filter(([, f]) => typeof f === "function").map(([name, f]) => [name, call(f)])), null));
})();
"#;

/// The driver the engine calls. A host error is an object of a `tag` and a
/// `val`, thrown as it is or as the `payload` of an Error; it goes on as
/// it came. Everything else is `refused` with its own words.
const DRIVER: &str = r#"const tehas$run = $RUN;
const tehas$driver = {
  run(ctx) {
    let answer;
    try {
      answer = tehas$run(ctx);
    } catch (e) {
      const host = (v) => v !== null && typeof v === "object" && typeof v.tag === "string" && typeof v.val === "string";
      if (host(e)) throw e;
      if (host(e?.payload)) throw e.payload;
      let why = "a value that is no error";
      try {
        why = String(e);
      } catch {}
      throw { tag: "refused", val: `the driver threw: ${why}` };
    }
    if (typeof answer === "string") return answer;
    const promise = answer !== null && typeof answer === "object" && typeof answer.then === "function";
    throw { tag: "refused", val: promise ? "run answered a promise: a driver is synchronous" : "run answered no text" };
  },
};
export { tehas$driver as driver };
"#;

/// One file joined.
struct Module {
    /// Its place in the joined source.
    at: usize,
    exports: BTreeSet<String>,
}

struct Linker<'f> {
    file: &'f dyn Fn(&str) -> Option<String>,
    done: BTreeMap<String, Module>,
    /// The files being joined, outermost first: one met again is a ring.
    open: Vec<String>,
    /// The interfaces of `tehas` some file takes.
    tehas: BTreeSet<&'static str>,
    scopes: String,
}

fn module_name(at: usize) -> String {
    format!("{OWN}m{at}")
}

/// A JavaScript string of `s`, as JSON writes it.
fn quoted(s: &str) -> String {
    serde_json::Value::from(s).to_string()
}

impl Linker<'_> {
    /// Joins the file at `path` after the files it imports, once, and
    /// answers its place.
    fn module(&mut self, path: &str) -> Result<usize, String> {
        if let Some(m) = self.done.get(path) {
            return Ok(m.at);
        }
        if let Some(from) = self.open.iter().position(|p| p == path) {
            let ring = self.open[from..].join(", ");
            return Err(format!("{path}: files import each other in a ring: {ring}"));
        }
        if self.done.len() + self.open.len() >= FILES_MAX {
            return Err(format!("{path}: over {FILES_MAX} files to join"));
        }
        let text = (self.file)(path).ok_or_else(|| format!("{path}: not in dist/"))?;
        self.open.push(path.to_string());
        let scope = self
            .scope(path, &text)
            .map_err(|why| match why.starts_with("dist/") {
                // A file further in, which named itself.
                true => why,
                false => format!("{path}: {why}"),
            })?;
        self.open.pop();
        let at = self.done.len();
        self.scopes.push_str(&format!(
            "const {} = (() => {{\n{}{}\nreturn {OWN}freeze({{ __proto__: null",
            module_name(at),
            scope.head,
            scope.body
        ));
        for (name, value) in &scope.exports {
            self.scopes
                .push_str(&format!(", [{}]: {value}", quoted(name)));
        }
        self.scopes.push_str(" });\n})();\n");
        let exports = scope.exports.into_keys().collect();
        self.done.insert(path.to_string(), Module { at, exports });
        Ok(at)
    }

    /// What a file becomes inside its function.
    fn scope(&mut self, path: &str, text: &str) -> Result<Scope, String> {
        if text.contains(OWN) {
            return Err(format!(
                "it holds {OWN}, which the operator's names begin with"
            ));
        }
        let alloc = Allocator::default();
        let parsed = Parser::new(&alloc, text, SourceType::mjs()).parse();
        if parsed.fatal_error || !parsed.diagnostics.is_empty() {
            return Err("it does not parse as a module".to_string());
        }
        let program = &parsed.program;
        let semantic = SemanticBuilder::new().build(program).semantic;
        let scoping = semantic.scoping();
        let mut top = Top {
            functions: 0,
            refused: None,
        };
        top.visit_program(program);
        if let Some((at, why)) = top.refused {
            return Err(format!("line {}: {why}", line_of(text, at)));
        }

        let mut s = Scope::default();
        // Each change of the text: the span it takes and what stands there.
        let mut edits: Vec<(Span, String)> = Vec::new();
        for stmt in &program.body {
            let line = || line_of(text, stmt.span().start);
            match stmt {
                Statement::ImportDeclaration(d) => {
                    plain(d.with_clause.is_none() && d.phase.is_none(), line())?;
                    s.head.push_str(&self.import(path, d, line())?);
                    // An empty statement, so the code before it and after
                    // it stay two statements.
                    edits.push((d.span, ";".to_string()));
                }
                Statement::ExportDeclaration(d) => {
                    for name in declared(&d.declaration) {
                        s.export_local(scoping, &name, &name, line())?;
                    }
                    let keyword = Span::new(d.span.start, d.declaration.span().start);
                    edits.push((keyword, String::new()));
                }
                Statement::ExportNamedDeclaration(d) => {
                    for e in &d.specifiers {
                        let (local, name) = (named(&e.local)?, named(&e.exported)?);
                        s.export_local(scoping, &local, &name, line())?;
                    }
                    edits.push((d.span, ";".to_string()));
                }
                Statement::ExportFromDeclaration(d) => {
                    plain(d.with_clause.is_none(), line())?;
                    let spec = d.source.value.display().to_string();
                    for e in &d.specifiers {
                        let (from, name) = (named(&e.local)?, named(&e.exported)?);
                        let value = self.taken(path, &spec, &from, line())?;
                        s.export(&name, value, line())?;
                    }
                    if d.specifiers.is_empty() {
                        self.source(path, &spec, line())?;
                    }
                    edits.push((d.span, ";".to_string()));
                }
                Statement::ExportAllDeclaration(d) => {
                    plain(d.with_clause.is_none(), line())?;
                    let spec = d.source.value.display().to_string();
                    let Some(to) = self.source(path, &spec, line())? else {
                        return Err(format!("line {}: exports all of {TEHAS}", line()));
                    };
                    let (from, names) = {
                        let m = &self.done[&to];
                        (module_name(m.at), m.exports.clone())
                    };
                    match &d.exported {
                        Some(name) => s.export(&named(name)?, from, line())?,
                        None => {
                            for name in names.iter().filter(|n| *n != "default") {
                                s.stars
                                    .push((name.clone(), format!("{from}.{name}"), line()));
                            }
                        }
                    }
                    edits.push((d.span, ";".to_string()));
                }
                Statement::ExportDefaultDeclaration(d) => {
                    let kept = match &d.declaration {
                        ExportDefaultDeclarationKind::FunctionDeclaration(f) => f.id.as_ref(),
                        ExportDefaultDeclarationKind::ClassDeclaration(c) => c.id.as_ref(),
                        _ => None,
                    };
                    let inner = d.declaration.span();
                    if let Some(id) = kept {
                        s.export_local(scoping, id.name.as_str(), "default", line())?;
                        edits.push((Span::new(d.span.start, inner.start), String::new()));
                    } else {
                        // A property named `default`, so a function or a
                        // class with no name gets the name a module gives it.
                        let value = format!("{OWN}default");
                        edits.push((
                            Span::new(d.span.start, inner.start),
                            format!("const {value} = {{ default: ("),
                        ));
                        edits.push((Span::new(inner.end, d.span.end), ") }.default;".into()));
                        s.export("default", value, line())?;
                    }
                }
                _ => {}
            }
        }
        // A name of the file's own hides one it takes with a star; two
        // stars that give one name give none, so it is refused.
        for (name, value, line) in std::mem::take(&mut s.stars) {
            match s.exports.get(&name) {
                Some(_) if !s.starred.contains(&name) => {}
                Some(there) if *there == value => {}
                Some(_) => return Err(format!("line {line}: two files give the export {name}")),
                None => {
                    s.starred.insert(name.clone());
                    s.exports.insert(name, value);
                }
            }
        }
        edits.sort_by_key(|(span, _)| span.start);
        let mut from = 0usize;
        for (span, put) in edits {
            s.body.push_str(&text[from..span.start as usize]);
            s.body.push_str(&put);
            // The lines the edit took, so a line keeps its distance.
            let gone = span.source_text(text).matches('\n').count();
            s.body.push_str(&"\n".repeat(gone));
            from = span.end as usize;
        }
        s.body.push_str(&text[from..]);
        Ok(s)
    }

    /// The statements that bind what an import declaration takes.
    fn import(&mut self, path: &str, d: &ImportDeclaration, line: usize) -> Result<String, String> {
        let spec = d.source.value.display().to_string();
        let mut out = String::new();
        let to = self.source(path, &spec, line)?;
        for item in d.specifiers.iter().flatten() {
            let (local, value) = match item {
                ImportDeclarationSpecifier::ImportSpecifier(i) => (
                    i.local.name.as_str(),
                    self.taken(path, &spec, &named(&i.imported)?, line)?,
                ),
                ImportDeclarationSpecifier::ImportDefaultSpecifier(i) => (
                    i.local.name.as_str(),
                    self.taken(path, &spec, "default", line)?,
                ),
                ImportDeclarationSpecifier::ImportNamespaceSpecifier(i) => {
                    let value = match &to {
                        Some(to) => module_name(self.done[to].at),
                        None => {
                            self.tehas.extend(INTERFACES);
                            let all = INTERFACES.map(|i| format!("{i}: {OWN}api_{i}")).join(", ");
                            format!("{OWN}freeze({{ __proto__: null, {all} }})")
                        }
                    };
                    (i.local.name.as_str(), value)
                }
            };
            out.push_str(&format!("const {local} = {value};\n"));
        }
        Ok(out)
    }

    /// The value of the export `name` of what `spec` names from `path`.
    fn taken(&mut self, path: &str, spec: &str, name: &str, line: usize) -> Result<String, String> {
        match self.source(path, spec, line)? {
            Some(to) => {
                let m = &self.done[&to];
                if !m.exports.contains(name) {
                    return Err(format!("line {line}: {to} exports no {name}"));
                }
                Ok(format!("{}.{name}", module_name(m.at)))
            }
            None => {
                let Some(i) = INTERFACES.into_iter().find(|i| *i == name) else {
                    return Err(format!("line {line}: {TEHAS} has no {name} at run time"));
                };
                self.tehas.insert(i);
                Ok(format!("{OWN}api_{i}"))
            }
        }
    }

    /// The file `spec` names from `path`, joined; none for `tehas`.
    fn source(&mut self, path: &str, spec: &str, line: usize) -> Result<Option<String>, String> {
        if spec == TEHAS {
            return Ok(None);
        }
        let shown = super::super::shown(spec, false);
        if !(spec.starts_with("./") || spec.starts_with("../")) {
            return Err(format!(
                "line {line}: imports {shown}, which is neither {TEHAS} nor a file of dist/"
            ));
        }
        let to = super::resolve(path, spec)
            .map_err(|why| format!("line {line}: imports {shown}, {why}"))?;
        self.module(&to)?;
        Ok(Some(to))
    }
}

/// A file's code and exports inside its function.
#[derive(Default)]
struct Scope {
    /// The constants its imports became.
    head: String,
    body: String,
    /// Each export and the expression that gives its value.
    exports: BTreeMap<String, String>,
    stars: Vec<(String, String, usize)>,
    starred: BTreeSet<String>,
}

impl Scope {
    fn export(&mut self, name: &str, value: String, line: usize) -> Result<(), String> {
        match self.exports.insert(name.to_string(), value) {
            None => Ok(()),
            Some(_) => Err(format!("line {line}: exports {name} twice")),
        }
    }

    /// Exports the file's own `local` as `name`. Its value is read once,
    /// when the file has run, so one that is assigned anywhere is refused.
    fn export_local(
        &mut self,
        scoping: &Scoping,
        local: &str,
        name: &str,
        line: usize,
    ) -> Result<(), String> {
        let Some(symbol) = scoping
            .iter_bindings_in(scoping.root_scope_id())
            .find(|s| scoping.symbol_name(*s) == local)
        else {
            return Err(format!(
                "line {line}: exports {local}, which it does not declare"
            ));
        };
        if scoping.symbol_is_mutated(symbol) {
            return Err(format!(
                "line {line}: exports {local}, which it assigns again: an importer would keep its first value"
            ));
        }
        self.export(name, local.to_string(), line)
    }
}

fn plain(ok: bool, line: usize) -> Result<(), String> {
    match ok {
        true => Ok(()),
        false => Err(format!("line {line}: an import or export with attributes")),
    }
}

/// The name of an import or export, which has to be an identifier.
fn named(name: &ModuleExportName) -> Result<String, String> {
    match name {
        ModuleExportName::StringLiteral(_) => {
            Err("an import or export named by a string".to_string())
        }
        name => Ok(name.name().to_string()),
    }
}

/// The names a declaration binds.
fn declared(d: &Declaration) -> Vec<String> {
    struct Names(Vec<String>);
    impl<'a> Visit<'a> for Names {
        fn visit_binding_identifier(&mut self, it: &BindingIdentifier<'a>) {
            self.0.push(it.name.to_string());
        }
    }
    match d {
        Declaration::VariableDeclaration(v) => {
            let mut names = Names(Vec::new());
            for one in &v.declarations {
                names.visit_binding_pattern(&one.id);
            }
            names.0
        }
        Declaration::FunctionDeclaration(f) => f.id.iter().map(|i| i.name.to_string()).collect(),
        Declaration::ClassDeclaration(c) => c.id.iter().map(|i| i.name.to_string()).collect(),
        _ => Vec::new(),
    }
}

/// What a module may hold and a function's body may not, or means
/// otherwise there.
struct Top {
    functions: usize,
    refused: Option<(u32, &'static str)>,
}

impl Top {
    fn refuse(&mut self, at: u32, why: &'static str) {
        self.refused.get_or_insert((at, why));
    }
}

impl<'a> Visit<'a> for Top {
    fn visit_function(&mut self, it: &Function<'a>, flags: ScopeFlags) {
        self.functions += 1;
        walk::walk_function(self, it, flags);
        self.functions -= 1;
    }

    fn visit_arrow_function_expression(&mut self, it: &ArrowFunctionExpression<'a>) {
        self.functions += 1;
        walk::walk_arrow_function_expression(self, it);
        self.functions -= 1;
    }

    fn visit_await_expression(&mut self, it: &AwaitExpression<'a>) {
        if self.functions == 0 {
            self.refuse(
                it.span.start,
                "an await at the file's top: a driver is synchronous",
            );
        }
        walk::walk_await_expression(self, it);
    }

    fn visit_for_of_statement(&mut self, it: &ForOfStatement<'a>) {
        if it.r#await && self.functions == 0 {
            self.refuse(
                it.span.start,
                "an await at the file's top: a driver is synchronous",
            );
        }
        walk::walk_for_of_statement(self, it);
    }

    fn visit_import_expression(&mut self, it: &ImportExpression<'a>) {
        self.refuse(
            it.span.start,
            "an import(), which a run has nothing to load with",
        );
    }

    fn visit_import_meta(&mut self, it: &ImportMeta) {
        self.refuse(
            it.span.start,
            "import.meta, which a joined file has none of",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAIN: &str = "dist/driver/main.js";

    /// Joins `files`, the first the entry, each a name in `dist/driver/`.
    fn join(files: &[(&str, &str)]) -> Result<String, String> {
        let at = |name: &str| format!("dist/driver/{name}");
        link(&at(files[0].0), "tehas:plugin", "2.0.0", &|path| {
            files
                .iter()
                .find(|(name, _)| at(name) == path)
                .map(|(_, text)| text.to_string())
        })
    }

    fn refused(files: &[(&str, &str)], why: &str) {
        let got = join(files).expect_err("it is refused");
        assert!(got.contains(why), "{got:?} does not say {why:?}");
    }

    const RUNS: &str = "export function run(ctx) { return ctx; }\n";

    #[test]
    fn the_world_is_imported_once_at_the_top_and_only_what_is_taken() {
        let got = join(&[
            (
                "main.js",
                "import { log } from \"tehas\";\nimport { a } from \"./a.js\";\nexport function run() { log.log(a); return a; }\n",
            ),
            ("a.js", "import { log } from \"tehas\";\nexport const a = \"x\";\n"),
        ])
        .expect("it joins");
        assert!(
            got.starts_with("import * as tehas$host_log from \"tehas:plugin/log@2.0.0\";\nconst "),
            "{got}"
        );
        assert_eq!(got.matches("import ").count(), 1, "{got}");
        assert!(
            got.ends_with("export { tehas$driver as driver };\n"),
            "{got}"
        );
    }

    #[test]
    fn a_file_is_joined_once_and_after_the_files_it_imports() {
        let got = join(&[
            (
                "main.js",
                "import \"./a.js\";\nimport \"./b.js\";\nexport const run = () => \"\";\n",
            ),
            ("a.js", "import \"./b.js\";\nconst inA = 1;\n"),
            ("b.js", "const inB = 1;\n"),
        ])
        .expect("it joins");
        assert_eq!(got.matches("inB").count(), 1, "{got}");
        assert!(got.find("inB") < got.find("inA"), "{got}");
    }

    #[test]
    fn a_line_keeps_its_distance_from_the_next() {
        let got = join(&[(
            "main.js",
            "import {\n  log,\n} from \"tehas\";\nfirst();\nexport const run = () => \"\";\n",
        )])
        .expect("it joins");
        assert!(got.contains(";\n\n\nfirst();\n"), "{got}");
    }

    #[test]
    fn what_joining_would_change_the_meaning_of_is_refused_by_name() {
        refused(
            &[
                ("main.js", "import \"./a.js\";\n"),
                ("a.js", "import \"./main.js\";\n"),
            ],
            "in a ring: dist/driver/main.js, dist/driver/a.js",
        );
        refused(
            &[("main.js", "export let run = () => \"\";\nrun = null;\n")],
            "line 1: exports run, which it assigns again",
        );
        refused(
            &[("main.js", "export const run = () => import(\"./a.js\");\n")],
            "line 1: an import()",
        );
        refused(
            &[("main.js", "export const run = () => import.meta.url;\n")],
            "line 1: import.meta",
        );
        refused(
            &[("main.js", "await 1;\n")],
            "line 1: an await at the file's top",
        );
        refused(
            &[("main.js", "const tehas$m0 = 1;\n")],
            "the operator's names begin with",
        );
    }

    #[test]
    fn what_names_nothing_is_refused_by_name() {
        refused(
            &[("main.js", "export const go = 1;\n")],
            "it exports no run",
        );
        refused(
            &[("main.js", "import { b } from \"./a.js\";\n"), ("a.js", "")],
            "line 1: dist/driver/a.js exports no b",
        );
        refused(
            &[("main.js", "\nimport \"./a.js\";\n")],
            "dist/driver/a.js: not in dist/",
        );
        refused(
            &[("main.js", "import \"node:fs\";\n")],
            "neither tehas nor a file",
        );
        refused(
            &[("main.js", "import \"../../../x.js\";\n")],
            "outside dist/",
        );
        refused(
            &[("main.js", "import { types } from \"tehas\";\n")],
            "tehas has no types at run time",
        );
        refused(
            &[
                (
                    "main.js",
                    "export * from \"./a.js\";\nexport * from \"./b.js\";\n",
                ),
                ("a.js", RUNS),
                ("b.js", RUNS),
            ],
            "two files give the export run",
        );
        refused(&[("main.js", "export const run = ;\n")], "does not parse");
    }

    #[test]
    fn a_reason_names_the_file_it_is_of() {
        let got = join(&[
            ("main.js", "import \"./a.js\";\n"),
            ("a.js", "\nawait 1;\n"),
        ])
        .expect_err("it is refused");
        assert_eq!(
            got,
            "dist/driver/a.js: line 2: an await at the file's top: a driver is synchronous"
        );
        assert!(join(&[("main.js", RUNS)]).is_ok(), "{MAIN} alone joins");
    }
    /// Reaches the files of `files`, the first the entry, each a name in
    /// `dist/driver/`.
    fn reached(files: &[(&str, &str)]) -> Result<Vec<String>, String> {
        let at = |name: &str| format!("dist/driver/{name}");
        reaches(&at(files[0].0), &|path| {
            files
                .iter()
                .find(|(name, _)| at(name) == path)
                .map(|(_, text)| text.to_string())
        })
    }

    #[test]
    fn reaching_walks_each_import_once_and_no_further_than_it_reaches() {
        let got = reached(&[
            ("main.js", "import \"./a.js\";\nimport \"./b.js\";\n"),
            ("a.js", "import \"./b.js\";\nconst inA = 1;\n"),
            ("b.js", "const inB = 1;\n"),
            ("aside.js", "const no = 1;\n"),
        ])
        .expect("they reach");
        assert_eq!(
            got,
            vec![
                "dist/driver/a.js",
                "dist/driver/b.js",
                "dist/driver/main.js"
            ],
            "the reached files, by name; the file no import names is none of them"
        );
    }

    #[test]
    fn the_world_a_file_imports_is_no_file_to_reach() {
        let got = reached(&[("main.js", "import { log } from \"tehas\";\nlog.log(1);\n")])
            .expect("it reaches");
        assert_eq!(
            got,
            vec![MAIN.to_string()],
            "an import of the world reaches no file of the plugin"
        );
    }

    #[test]
    fn a_file_no_import_can_answer_for_is_no_reach_at_all() {
        let got = reached(&[("main.js", "import \"./gone.js\";\n")])
            .expect_err("the missing file refuses the reach");
        assert!(got.contains("dist/driver/gone.js: not in dist/"), "{got:?}");
    }

    #[test]
    fn a_ring_is_no_reach_at_all() {
        let got = reached(&[
            ("main.js", "import \"./a.js\";\n"),
            ("a.js", "import \"./main.js\";\n"),
        ])
        .expect_err("the ring refuses the reach");
        assert!(got.contains("in a ring"), "{got:?}");
    }
}
