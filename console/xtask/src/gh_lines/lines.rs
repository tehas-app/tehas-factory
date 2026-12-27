//! Where a file of pi-rukas says a `gh` line, and which words the line has.

use std::collections::BTreeMap;

use super::source::{Lit, Tok, HOLE};
use super::GH;

/// A `gh` line at its place.
#[derive(Debug)]
pub struct Said {
    pub line: u32,
    /// Its words after `gh`. A hole is a part the program fills in, or a value
    /// that a prompt leaves to its reader, `<n>`.
    pub words: Vec<String>,
    /// Whether they are the words of a call, which are never prose.
    pub run: bool,
    /// Whether some of its words are spread in from another place.
    pub spread: bool,
}

/// What a file says of `gh`.
#[derive(Debug, Default)]
pub struct Says {
    pub lines: Vec<Said>,
    /// Where `gh` stands as a word alone and is not seen to be run.
    pub alone: Vec<u32>,
}

pub fn of(toks: &[Tok]) -> Says {
    let mut texts = BTreeMap::new();
    constants(toks, &mut texts);
    let mut says = Says::default();
    walk(toks, &texts, &mut says);
    says
}

/// Every `const NAME = "text"` of the file; none for a name that has two.
fn constants(toks: &[Tok], out: &mut BTreeMap<String, Option<String>>) {
    for two in toks.windows(2) {
        let [Tok::Code(code), Tok::Lit(lit)] = two else {
            continue;
        };
        let name = code.trim_end().strip_suffix('=').map(str::trim_end);
        let name = name.and_then(|c| c.rsplit_once("const ")).map(|(_, n)| n);
        if let Some(name) = name.filter(|n| lit.holes.is_empty() && is_name(n)) {
            let text = Some(lit.said());
            let twice = out.insert(name.to_string(), text).is_some();
            if twice {
                out.insert(name.to_string(), None);
            }
        }
    }
    for tok in toks {
        if let Tok::Lit(lit) = tok {
            lit.holes.iter().for_each(|h| constants(h, out));
        }
    }
}

fn is_name(said: &str) -> bool {
    !said.is_empty() && said.chars().all(|c| c.is_alphanumeric() || c == '_')
}

type Texts = BTreeMap<String, Option<String>>;

fn walk(toks: &[Tok], texts: &Texts, says: &mut Says) {
    for (n, tok) in toks.iter().enumerate() {
        let Tok::Lit(lit) = tok else { continue };
        let before = match n.checked_sub(1).map(|n| &toks[n]) {
            Some(Tok::Code(code)) => code.trim_end(),
            _ => "",
        };
        let at = lit.text.first().map_or(0, |(_, line)| *line);
        // The words a call of `gh api` gets from another place of the file.
        let own = (lit.said() == "graphql" && before.ends_with('[')).then_some(n);
        if let Some(from) = own.or_else(|| run_at(toks, n)) {
            let (mut words, spread) = listed(&toks[from..], texts);
            if own.is_some() {
                words.insert(0, "api".to_string());
            }
            let line = match &toks[from] {
                Tok::Lit(first) => first.text.first().map_or(at, |(_, line)| *line),
                Tok::Code(_) => at,
            };
            says.lines.push(Said {
                line,
                words,
                run: true,
                spread,
            });
        } else if lit.said() == GH {
            says.alone.push(at);
        } else {
            mentions(lit, texts, says);
        }
        lit.holes.iter().for_each(|h| walk(h, texts, says));
    }
}

/// Where the words of the `gh` that `toks[n]` runs begin: the first literal of
/// the list behind it, `"gh", { argv: ["pr", ...] }` or `"gh", ["pr", ...]`.
fn run_at(toks: &[Tok], n: usize) -> Option<usize> {
    if !matches!(&toks[n], Tok::Lit(lit) if lit.said() == GH) {
        return None;
    }
    for (m, tok) in toks.iter().enumerate().skip(n + 1).take(4) {
        let Tok::Code(code) = tok else { continue };
        let code: String = code.split_whitespace().collect();
        if code == ",[" || code.ends_with("argv:[") {
            return Some(m + 1);
        }
        if code.contains([';', ')']) {
            return None;
        }
    }
    None
}

/// The words of the list that `toks` stands in, from its first literal on.
fn listed(toks: &[Tok], texts: &Texts) -> (Vec<String>, bool) {
    let (mut words, mut spread) = (Vec::new(), false);
    // The element read so far: its code, and its literal if it has one.
    let (mut code, mut lit) = (String::new(), None);
    let mut depth = 0u32;
    let mut ended = |code: &mut String, lit: &mut Option<&Lit>| {
        let said = std::mem::take(code);
        let said = said.trim();
        let word = match lit.take() {
            Some(lit) if said.is_empty() => with_texts(&lit.said(), &lit.holes, texts),
            None if said.is_empty() => return,
            _ => {
                spread |= said.starts_with("...");
                text_of(said, texts)
            }
        };
        words.push(word);
    };
    for tok in toks {
        let more = match tok {
            Tok::Lit(more) => {
                lit = Some(more);
                continue;
            }
            Tok::Code(more) => more,
        };
        for c in more.chars() {
            match c {
                '[' | '(' | '{' => depth += 1,
                ']' if depth == 0 => {
                    ended(&mut code, &mut lit);
                    return (words, spread);
                }
                ']' | ')' | '}' => depth = depth.saturating_sub(1),
                ',' if depth == 0 => {
                    ended(&mut code, &mut lit);
                    continue;
                }
                _ => {}
            }
            code.push(c);
        }
    }
    (words, spread)
}

/// The text that the code `said` names, or a hole.
fn text_of(said: &str, texts: &Texts) -> String {
    let text = texts.get(said).cloned().flatten();
    text.unwrap_or_else(|| HOLE.to_string())
}

/// `said` with the text of each hole that names one.
fn with_texts(said: &str, holes: &[Vec<Tok>], texts: &Texts) -> String {
    let mut holes = holes.iter();
    let mut out = String::new();
    for c in said.chars() {
        match (c, holes.next_if_hole(c)) {
            (_, Some([Tok::Code(code)])) => out.push_str(&text_of(code.trim(), texts)),
            _ => out.push(c),
        }
    }
    out
}

trait NextIfHole<'a> {
    fn next_if_hole(&mut self, c: char) -> Option<&'a [Tok]>;
}

impl<'a, I: Iterator<Item = &'a Vec<Tok>>> NextIfHole<'a> for I {
    fn next_if_hole(&mut self, c: char) -> Option<&'a [Tok]> {
        (c == HOLE)
            .then(|| self.next())
            .flatten()
            .map(Vec::as_slice)
    }
}

/// Every `gh` with words behind it in the text of a literal.
fn mentions(lit: &Lit, texts: &Texts, says: &mut Says) {
    let text = &lit.text;
    let part_of_word = |c: char| c.is_alphanumeric() || "_./-".contains(c);
    for n in 0..text.len() {
        let is = |at: usize, c: char| text.get(at).is_some_and(|(t, _)| *t == c);
        if !is(n, 'g') || !is(n + 1, 'h') || !is(n + 2, ' ') {
            continue;
        }
        let before = n.checked_sub(1).map(|n| text[n].0);
        if before.is_some_and(part_of_word) {
            continue;
        }
        let end = match before {
            Some('(') => ')',
            Some(quote @ ('`' | '"' | '\'')) => quote,
            _ => '`',
        };
        let rest = text[n + 3..].iter().map(|(c, _)| *c);
        let said: String = rest.take_while(|c| *c != end && *c != '\n').collect();
        let skip = text[..n + 3].iter().filter(|(c, _)| *c == HOLE).count();
        let said = with_texts(&said, &lit.holes[skip..], texts);
        says.lines.push(Said {
            line: text[n].1,
            words: split(&placeholders(&said)),
            run: false,
            spread: false,
        });
    }
}

/// `said` with a hole for each `<value>`.
fn placeholders(said: &str) -> String {
    let mut out = String::new();
    let mut rest = said;
    while let Some((head, tail)) = rest.split_once('<') {
        out.push_str(head);
        match tail.split_once('>') {
            Some((_, after)) => {
                out.push(HOLE);
                rest = after;
            }
            None => {
                out.push('<');
                rest = tail;
            }
        }
    }
    out + rest
}

/// The words as a shell splits them, up to where the line ends: at a pipe, a
/// `;`, a `&&`, a bracket or a dash that is a sentence's.
fn split(said: &str) -> Vec<String> {
    let mut words = Vec::new();
    let (mut word, mut quote, mut any) = (String::new(), None, false);
    // A hole before a flag is its own word: what is in it ends with a space.
    let said = said.replace(&format!("{HOLE}--"), &format!("{HOLE} --"));
    for c in said.chars().chain([' ']) {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => word.push(c),
            (None, '"' | '\'') => (quote, any) = (Some(c), true),
            (None, c) if c.is_whitespace() => {
                let word = std::mem::take(&mut word);
                if matches!(word.as_str(), "|" | "&&" | "—" | ";") || word.starts_with('(') {
                    return words;
                }
                if any || !word.is_empty() {
                    words.push(word);
                }
                any = false;
            }
            (None, c) => word.push(c),
        }
    }
    words.extend((quote.is_some()).then_some(word));
    words
}
