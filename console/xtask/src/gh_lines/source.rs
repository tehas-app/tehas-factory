//! What gh-lines reads of a TypeScript file: its string literals, with the
//! code between them. A file that does not read as one is an error.

use std::iter::Peekable;
use std::vec::IntoIter;

/// Stands in a literal's text for a part that the program fills in.
pub const HOLE: char = '\0';

#[derive(Debug)]
pub enum Tok {
    /// Code without its comments.
    Code(String),
    Lit(Lit),
}

/// A string, or a template with a [`HOLE`] for each ``.
#[derive(Debug, Default)]
pub struct Lit {
    /// Each character, with the line it stands on.
    pub text: Vec<(char, u32)>,
    pub holes: Vec<Vec<Tok>>,
}

impl Lit {
    pub fn said(&self) -> String {
        self.text.iter().map(|(c, _)| c).collect()
    }
}

struct Reader {
    chars: Peekable<IntoIter<char>>,
    line: u32,
}

pub fn read(text: &str) -> Result<Vec<Tok>, String> {
    let chars = text.chars().collect::<Vec<_>>().into_iter().peekable();
    let mut reader = Reader { chars, line: 1 };
    reader
        .code(false)
        .map_err(|why| format!("{}: {why}", reader.line))
}

/// Whether a `/` after this code begins a regular expression.
fn regex_next(code: &str) -> bool {
    let code = code.trim_end();
    let word = code.rsplit(|c: char| !c.is_alphanumeric()).next();
    code.is_empty()
        || code.ends_with(|c| "(,=:[!&|?{};+>".contains(c))
        || matches!(word, Some("return" | "typeof" | "case"))
}

impl Reader {
    fn next(&mut self) -> Option<char> {
        let c = self.chars.next()?;
        self.line += u32::from(c == '\n');
        Some(c)
    }

    /// The code up to the end of the file, or to the `}` that ends a hole.
    fn code(&mut self, hole: bool) -> Result<Vec<Tok>, String> {
        let mut out = Vec::new();
        let mut code = String::new();
        let mut depth = 0u32;
        // A literal ends an expression, so a `/` after it divides.
        let mut after_lit = false;
        while let Some(c) = self.next() {
            let peeked = self.chars.peek().copied();
            match (c, peeked) {
                ('/', Some('/')) => while self.chars.next_if(|c| *c != '\n').is_some() {},
                ('/', Some('*')) => self.comment()?,
                ('/', _) if !after_lit && regex_next(&code) => {
                    self.regex()?;
                    code.push_str("/r/");
                }
                ('"' | '\'' | '`', _) => {
                    let lit = self.literal(c)?;
                    out.push(Tok::Code(std::mem::take(&mut code)));
                    out.push(Tok::Lit(lit));
                    after_lit = true;
                    continue;
                }
                ('}', _) if depth == 0 => {
                    if !hole {
                        return Err("a } that closes nothing".to_string());
                    }
                    out.push(Tok::Code(code));
                    return Ok(out);
                }
                _ => {
                    match c {
                        '{' => depth += 1,
                        '}' => depth -= 1,
                        _ => {}
                    }
                    code.push(c);
                }
            }
            after_lit &= code.trim().is_empty();
        }
        if hole || depth > 0 {
            return Err("the file ends inside a { or a template".to_string());
        }
        out.push(Tok::Code(code));
        Ok(out)
    }

    fn comment(&mut self) -> Result<(), String> {
        self.next();
        while let Some(c) = self.next() {
            if c == '*' && self.chars.next_if_eq(&'/').is_some() {
                return Ok(());
            }
        }
        Err("a comment that does not end".to_string())
    }

    fn regex(&mut self) -> Result<(), String> {
        let mut class = false;
        while let Some(c) = self.next() {
            match c {
                '\\' => {
                    self.next();
                }
                '[' => class = true,
                ']' => class = false,
                '/' if !class => return Ok(()),
                '\n' => break,
                _ => {}
            }
        }
        Err("a regular expression that does not end on its line".to_string())
    }

    fn literal(&mut self, quote: char) -> Result<Lit, String> {
        let mut lit = Lit::default();
        loop {
            let line = self.line;
            match self.next() {
                None => return Err("a string that does not end".to_string()),
                Some('\n') if quote != '`' => {
                    return Err("a string that does not end on its line".to_string())
                }
                Some(c) if c == quote => return Ok(lit),
                Some('\\') => match self.next() {
                    Some('n') => lit.text.push(('\n', line)),
                    Some('\n') | None => {}
                    Some(c) => lit.text.push((c, line)),
                },
                Some('$') if quote == '`' && self.chars.next_if_eq(&'{').is_some() => {
                    lit.text.push((HOLE, line));
                    let hole = self.code(true)?;
                    lit.holes.push(hole);
                }
                Some(c) => lit.text.push((c, line)),
            }
        }
    }
}
