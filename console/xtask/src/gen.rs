//! The generator of the dispatcher's text fixture suites. The spec at
//! `tests/fixtures/text-spec.json` holds the cases and their shared
//! fragments;
//! this module turns it into the nine `text_*.json` files under
//! `dispatch/tests/fixtures/`, the only program that writes them. A
//! fragment is a named value the cases share, used as `{"$": "name"}`;
//! a `from` key is gone and each case name says what the case pins.
//! `tests/gen_text_fixtures.rs` regenerates and compares byte for byte,
//! so an edit to a rendered file by hand fails the gate.
//!
//! `xtask gen-text-fixtures --out <fixtures dir>` renders the committed
//! spec into that directory. 0 on a render; 64 on bad arguments; 65 when
//! the spec does not parse or does not validate.

use std::collections::BTreeSet;
use std::process::ExitCode;

/// The case keys the harness reads, in the order the renderer writes
/// them. A case may use any subset; `case` comes first.
const CASE_KEYS: [&str; 22] = [
    "case",
    "nobody",
    "note",
    "settings",
    "snapshot",
    "queue",
    "label_events",
    "ready_at",
    "blocked_by",
    "notes",
    "states",
    "planned",
    "world",
    "park_q",
    "parked",
    "asked",
    "work",
    "ready",
    "after",
    "drop",
    "expect",
    "dry",
];

/// A JSON value as the generator keeps it: numbers by their literal text
/// and objects as an ordered list, so a render repeats what the spec
/// says, byte for byte.
#[derive(Clone)]
enum Json {
    Null,
    Bool(bool),
    Num(String),
    Str(String),
    List(Vec<Json>),
    Map(Vec<(String, Json)>),
}

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
}

fn parse(text: &str) -> Result<Json, String> {
    let mut p = Parser {
        b: text.as_bytes(),
        i: 0,
    };
    p.ws();
    let v = p.value()?;
    p.ws();
    if p.i != p.b.len() {
        return Err(format!("trailing text at byte {}", p.i));
    }
    Ok(v)
}

impl<'a> Parser<'a> {
    fn ws(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\n' | b'\r') {
            self.i += 1;
        }
    }

    fn peek(&self) -> Result<u8, String> {
        self.b
            .get(self.i)
            .copied()
            .ok_or_else(|| "unexpected end of the spec".to_string())
    }

    fn eat(&mut self, c: u8) -> Result<(), String> {
        if self.peek()? == c {
            self.i += 1;
            Ok(())
        } else {
            Err(format!(
                "byte {} is {:?}, not {:?}",
                self.i, self.b[self.i], c as char
            ))
        }
    }

    fn lit(&mut self, word: &str) -> Result<(), String> {
        if self.b[self.i..].starts_with(word.as_bytes()) {
            self.i += word.len();
            Ok(())
        } else {
            Err(format!("byte {}: expected {word}", self.i))
        }
    }

    fn value(&mut self) -> Result<Json, String> {
        match self.peek()? {
            b'{' => self.map(),
            b'[' => self.list(),
            b'"' => Ok(Json::Str(self.string()?)),
            b't' => {
                self.lit("true")?;
                Ok(Json::Bool(true))
            }
            b'f' => {
                self.lit("false")?;
                Ok(Json::Bool(false))
            }
            b'n' => {
                self.lit("null")?;
                Ok(Json::Null)
            }
            c if c == b'-' || c.is_ascii_digit() => self.num(),
            c => Err(format!("byte {}: unexpected {:?}", self.i, c as char)),
        }
    }

    fn num(&mut self) -> Result<Json, String> {
        let start = self.i;
        while self.i < self.b.len()
            && matches!(
                self.b[self.i],
                b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9'
            )
        {
            self.i += 1;
        }
        if start == self.i {
            return Err(format!("byte {}: not a number", self.i));
        }
        Ok(Json::Num(
            String::from_utf8_lossy(&self.b[start..self.i]).into_owned(),
        ))
    }

    fn map(&mut self) -> Result<Json, String> {
        self.eat(b'{')?;
        let mut out = Vec::new();
        self.ws();
        if self.peek()? == b'}' {
            self.i += 1;
            return Ok(Json::Map(out));
        }
        loop {
            self.ws();
            let k = self.string()?;
            self.ws();
            self.eat(b':')?;
            self.ws();
            let v = self.value()?;
            out.push((k, v));
            self.ws();
            match self.peek()? {
                b',' => self.i += 1,
                b'}' => {
                    self.i += 1;
                    return Ok(Json::Map(out));
                }
                _ => return Err(format!("byte {}: in an object", self.i)),
            }
        }
    }

    fn list(&mut self) -> Result<Json, String> {
        self.eat(b'[')?;
        let mut out = Vec::new();
        self.ws();
        if self.peek()? == b']' {
            self.i += 1;
            return Ok(Json::List(out));
        }
        loop {
            self.ws();
            out.push(self.value()?);
            self.ws();
            match self.peek()? {
                b',' => self.i += 1,
                b']' => {
                    self.i += 1;
                    return Ok(Json::List(out));
                }
                _ => return Err(format!("byte {}: in a list", self.i)),
            }
        }
    }

    fn string(&mut self) -> Result<String, String> {
        self.eat(b'"')?;
        let mut out = String::new();
        loop {
            let c = self.peek()?;
            self.i += 1;
            match c {
                b'"' => return Ok(out),
                b'\\' => {
                    let e = self.peek()?;
                    self.i += 1;
                    match e {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => out.push(self.hex4()?),
                        _ => return Err(format!("byte {}: bad escape", self.i - 1)),
                    }
                }
                _ => {
                    // Copy the whole UTF-8 sequence.
                    let start = self.i - 1;
                    let n = if c < 0x80 {
                        1
                    } else if c >> 5 == 0b110 {
                        2
                    } else if c >> 4 == 0b1110 {
                        3
                    } else {
                        4
                    };
                    if self.i + n - 1 > self.b.len() {
                        return Err(format!("byte {}: a short string", start));
                    }
                    out.push_str(
                        std::str::from_utf8(&self.b[start..start + n])
                            .map_err(|e| format!("byte {}: {e}", self.i))?,
                    );
                    self.i += n - 1;
                }
            }
        }
    }

    fn hex4(&mut self) -> Result<char, String> {
        let hi = self.hex()?;
        let c = if (0xd800..0xdc00).contains(&hi) {
            self.eat(b'u')?;
            let lo = self.hex()?;
            if !(0xdc00..0xe000).contains(&lo) {
                return Err(format!("byte {}: a lone high surrogate", self.i));
            }
            char::from_u32(0x10000 + ((hi - 0xd800) << 10) + (lo - 0xdc00))
        } else {
            char::from_u32(hi)
        }
        .ok_or_else(|| format!("byte {}: not a character", self.i))?;
        Ok(c)
    }

    fn hex(&mut self) -> Result<u32, String> {
        if self.i + 4 > self.b.len() {
            return Err(format!("byte {}: a short escape", self.i));
        }
        let word = std::str::from_utf8(&self.b[self.i..self.i + 4])
            .map_err(|e| format!("byte {}: {e}", self.i))?;
        let v = u32::from_str_radix(word, 16).map_err(|e| format!("byte {}: {e}", self.i))?;
        self.i += 4;
        Ok(v)
    }
}

fn esc(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn write_json(v: &Json, out: &mut String) {
    match v {
        Json::Null => out.push_str("null"),
        Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Json::Num(n) => out.push_str(n),
        Json::Str(s) => esc(s, out),
        Json::List(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write_json(item, out);
            }
            out.push(']');
        }
        Json::Map(pairs) => {
            out.push('{');
            for (i, (k, v)) in pairs.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                esc(k, out);
                out.push_str(": ");
                write_json(v, out);
            }
            out.push('}');
        }
    }
}

/// Replace every `{"$": "name"}` with the named fragment, so each case
/// stands on its own before it is rendered.
fn resolve(v: &Json, defs: &[(String, Json)], depth: usize) -> Result<Json, String> {
    if depth > 32 {
        return Err("a fragment nests too deep".to_string());
    }
    Ok(match v {
        Json::Map(pairs) => {
            if pairs.len() == 1 && pairs[0].0 == "$" {
                let Json::Str(name) = &pairs[0].1 else {
                    return Err(format!(
                        "the use of a fragment is not a name: {}",
                        name_word(&pairs[0].1)
                    ));
                };
                let (_, found) = defs
                    .iter()
                    .find(|(k, _)| k == name)
                    .ok_or_else(|| format!("no fragment named {name}"))?;
                return resolve(found, defs, depth + 1);
            }
            Json::Map(
                pairs
                    .iter()
                    .map(|(k, v)| Ok((k.clone(), resolve(v, defs, depth + 1)?)))
                    .collect::<Result<Vec<_>, String>>()?,
            )
        }
        Json::List(items) => Json::List(
            items
                .iter()
                .map(|v| resolve(v, defs, depth + 1))
                .collect::<Result<Vec<_>, String>>()?,
        ),
        Json::Bool(b) => Json::Bool(*b),
        Json::Num(n) => Json::Num(n.clone()),
        Json::Str(s) => Json::Str(s.clone()),
        Json::Null => Json::Null,
    })
}

/// A short word for the value, for an error about a bad use of a
/// fragment.
fn name_word(v: &Json) -> String {
    match v {
        Json::Str(s) => s.clone(),
        Json::Num(n) => n.clone(),
        _ => "?".to_string(),
    }
}

/// The bytes of one suite: each case on its own lines, the keys of a
/// case in the order of CASE_KEYS with `case` first, and every nested
/// value in the compact one-line form the harness reads.
fn render_cases(cases: &[Json], defs: &[(String, Json)], suite: &str) -> Result<String, String> {
    let mut names = BTreeSet::new();
    let mut entries: Vec<String> = Vec::new();
    for c in cases {
        let Json::Map(pairs) = c else {
            return Err(format!("{suite}: a case is not an object"));
        };
        if pairs.is_empty() || pairs[0].0 != "case" {
            return Err(format!("{suite}: a case must start with its name"));
        }
        let Json::Str(name) = &pairs[0].1 else {
            return Err(format!("{suite}: a case name is not text"));
        };
        if name.trim().is_empty() {
            return Err(format!("{suite}: a case has no name"));
        }
        if !names.insert(name.clone()) {
            return Err(format!("{suite}: the case {name} is named twice"));
        }
        for (k, _) in pairs {
            if !CASE_KEYS.contains(&k.as_str()) {
                return Err(format!("{suite}: {name}: no such case key {k}"));
            }
        }
        let mut el = "    {\"case\": ".to_string();
        esc(name, &mut el);
        el.push(',');
        let mut body = Vec::new();
        for (k, v) in &pairs[1..] {
            let resolved = resolve(v, defs, 0)?;
            let mut value = String::new();
            write_json(&resolved, &mut value);
            body.push(format!("     {}: {}", esc_of(k), value));
        }
        if body.is_empty() {
            el.pop();
        }
        for (i, line) in body.iter().enumerate() {
            el.push('\n');
            el.push_str(line);
            el.push(if i + 1 == body.len() { '}' } else { ',' });
        }
        entries.push(el);
    }
    let mut out = String::from("{\n  \"cases\": [\n");
    for (i, e) in entries.iter().enumerate() {
        out.push_str(e);
        if i + 1 < entries.len() {
            out.push_str(",\n");
        }
    }
    out.push('\n');
    out.push_str("  ]\n}\n");
    Ok(out)
}

/// `esc` into a returned String, for keys.
fn esc_of(s: &str) -> String {
    let mut out = String::new();
    esc(s, &mut out);
    out
}

/// Render every suite of the spec: the file stem and its bytes.
fn render(spec: &str) -> Result<Vec<(String, String)>, String> {
    let root = parse(spec)?;
    let Json::Map(root) = &root else {
        return Err("the spec is not an object".to_string());
    };
    let mut defs: Vec<(String, Json)> = Vec::new();
    let mut suites: Vec<(String, Vec<Json>)> = Vec::new();
    for (k, v) in root {
        match k.as_str() {
            "defs" => {
                let Json::Map(d) = v else {
                    return Err("defs is not an object".to_string());
                };
                defs = d.clone();
            }
            "suites" => {
                let Json::Map(s) = v else {
                    return Err("suites is not an object".to_string());
                };
                for (name, v) in s {
                    let Json::List(cs) = v else {
                        return Err(format!("the suite {name} is not a list"));
                    };
                    suites.push((name.clone(), cs.clone()));
                }
            }
            other => return Err(format!("no such spec key {other}")),
        }
    }
    if suites.is_empty() {
        return Err("the spec holds no suites".to_string());
    }
    let mut out = Vec::new();
    for (name, cases) in &suites {
        out.push((name.clone(), render_cases(cases, &defs, name)?));
    }
    Ok(out)
}

/// The task: `gen-text-fixtures --out <fixtures dir>` renders the
/// committed spec into that directory, one file per suite.
pub fn run(args: &[String]) -> ExitCode {
    const USAGE: &str = "xtask: usage: xtask gen-text-fixtures --out <fixtures dir>";
    if args.len() != 2 || args[0] != "--out" {
        eprintln!("{USAGE}");
        return ExitCode::from(64);
    }
    let dir = std::path::Path::new(&args[1]);
    let spec = match std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/text-spec.json"
    )) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("xtask: gen-text-fixtures: the spec: {e}");
            return ExitCode::from(65);
        }
    };
    let files = match render(&spec) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("xtask: gen-text-fixtures: {e}");
            return ExitCode::from(65);
        }
    };
    for (stem, bytes) in &files {
        if let Err(e) = std::fs::write(dir.join(format!("{stem}.json")), bytes) {
            eprintln!("xtask: gen-text-fixtures: {stem}.json: {e}");
            return ExitCode::from(65);
        }
    }
    tehas_core::outln!(
        "xtask: gen-text-fixtures: wrote {} suites to {}",
        files.len(),
        dir.display()
    );
    ExitCode::SUCCESS
}
