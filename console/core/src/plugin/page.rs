//! A plugin's page as a browser's tokenizer reads it: html5ever, the
//! tokenizer of the WHATWG HTML standard, so tags, comments, character
//! references and the text of raw text elements are what a browser reads.
//! Vetting (dist/web.rs) and the gate's policy (tehas-plugin, gate/csp.rs)
//! both read a page through this.
//!
//! A tokenizer alone does not know where the tree builder leaves raw text
//! alone (inside `<svg>`, for one): it reads the text of every element
//! named in `RAW` as raw text, and a reader that must not be misled refuses
//! what that text could hide (a `<`, an `&`).

use html5ever::tendril::StrTendril;
use html5ever::tokenizer::{
    states::RawKind, BufferQueue, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer,
    TokenizerOpts,
};
use std::cell::RefCell;

/// What a page holds, in order. Text outside a raw text element, end tags
/// and the doctype are left out: no reader here needs them.
#[derive(Debug, PartialEq, Eq)]
pub enum Part {
    /// A start tag: its name and its attributes, each name and value as a
    /// browser reads them (lower case, character references decoded),
    /// its line, and for a raw text element the text up to its end tag.
    Tag {
        name: String,
        attrs: Vec<(String, String)>,
        line: usize,
        body: Option<String>,
    },
    /// A comment, or what a browser reads as one (`<?`, `<!x`, `</ `).
    Comment { line: usize },
    /// A parse error of the tokenizer, which a browser recovers from in a
    /// way a reader would have to know.
    Error { why: String, line: usize },
}

/// The elements whose text a browser reads as raw text to their end tag,
/// with the tokenizer's state for it. `plaintext` is the rest of the page.
const RAW: [(&str, Raw); 10] = [
    ("script", Raw::Script),
    ("style", Raw::Text),
    ("xmp", Raw::Text),
    ("iframe", Raw::Text),
    ("noembed", Raw::Text),
    ("noframes", Raw::Text),
    ("noscript", Raw::Text),
    ("textarea", Raw::Rcdata),
    ("title", Raw::Rcdata),
    ("plaintext", Raw::Plain),
];

#[derive(Clone, Copy)]
enum Raw {
    Script,
    Text,
    Rcdata,
    Plain,
    None,
}

/// The parts of `doc`.
pub fn parts(doc: &str) -> Vec<Part> {
    let sink = Sink::default();
    let tok = Tokenizer::new(sink, TokenizerOpts::default());
    let input = BufferQueue::default();
    input.push_back(StrTendril::from_slice(doc));
    let _ = tok.feed(&input);
    tok.end();
    tok.sink.out.into_inner()
}

#[derive(Default)]
struct Sink {
    out: RefCell<Vec<Part>>,
    /// Whether the last part is a raw text element still taking text.
    open: RefCell<bool>,
}

impl Sink {
    fn push_text(&self, s: &str) {
        if !*self.open.borrow() {
            return;
        }
        if let Some(Part::Tag {
            body: Some(body), ..
        }) = self.out.borrow_mut().last_mut()
        {
            body.push_str(s);
        }
    }
}

impl TokenSink for Sink {
    type Handle = ();

    fn process_token(&self, token: Token, line: u64) -> TokenSinkResult<()> {
        let line = usize::try_from(line).unwrap_or(usize::MAX);
        match token {
            Token::TagToken(tag) if tag.kind == TagKind::StartTag => {
                let name = tag.name.to_string();
                let raw = RAW
                    .iter()
                    .find(|(n, _)| *n == name)
                    .map_or(Raw::None, |(_, r)| *r);
                let body = (!matches!(raw, Raw::None)).then(String::new);
                *self.open.borrow_mut() = body.is_some();
                self.out.borrow_mut().push(Part::Tag {
                    name,
                    attrs: tag
                        .attrs
                        .iter()
                        .map(|a| (a.name.local.to_string(), a.value.to_string()))
                        .collect(),
                    line,
                    body,
                });
                return match raw {
                    Raw::Script => TokenSinkResult::RawData(RawKind::ScriptData),
                    Raw::Text => TokenSinkResult::RawData(RawKind::Rawtext),
                    Raw::Rcdata => TokenSinkResult::RawData(RawKind::Rcdata),
                    Raw::Plain => TokenSinkResult::Plaintext,
                    Raw::None => TokenSinkResult::Continue,
                };
            }
            Token::TagToken(_) => *self.open.borrow_mut() = false,
            Token::CharacterTokens(s) => self.push_text(&s),
            Token::NullCharacterToken => self.push_text("\0"),
            Token::CommentToken(_) => self.out.borrow_mut().push(Part::Comment { line }),
            Token::ParseError(why) => self.out.borrow_mut().push(Part::Error {
                why: why.into_owned(),
                line,
            }),
            Token::DoctypeToken(_) | Token::EOFToken => {}
        }
        TokenSinkResult::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(name: &str, attrs: &[(&str, &str)], line: usize, body: Option<&str>) -> Part {
        Part::Tag {
            name: name.into(),
            attrs: attrs
                .iter()
                .map(|(n, v)| (n.to_string(), v.to_string()))
                .collect(),
            line,
            body: body.map(String::from),
        }
    }

    #[test]
    fn tags_are_read_as_a_browser_reads_them() {
        assert_eq!(
            parts("<!doctype html>\n<A HREF=\"x&amp;y\" title=a>t</a>\n<img src=&#97;.png />"),
            [
                tag("a", &[("href", "x&y"), ("title", "a")], 2, None),
                tag("img", &[("src", "a.png")], 3, None),
            ]
        );
    }

    #[test]
    fn a_raw_text_element_holds_its_text_to_its_end_tag() {
        assert_eq!(
            parts("<script type=module>a<b</scripty></script >\n<textarea>&lt;<!--</textarea>"),
            [
                tag("script", &[("type", "module")], 1, Some("a<b</scripty>")),
                tag("textarea", &[], 2, Some("<<!--")),
            ]
        );
        assert_eq!(
            parts("<style>a{}</style><title>x"),
            [
                tag("style", &[], 1, Some("a{}")),
                tag("title", &[], 1, Some("x")),
            ]
        );
    }

    #[test]
    fn comments_and_errors_are_said() {
        let got = parts("<!-- a --><? b ><p>a</p><1 x>");
        assert!(matches!(got[0], Part::Comment { line: 1 }), "{got:?}");
        assert!(matches!(got[1], Part::Error { .. }), "{got:?}");
        assert!(matches!(got[2], Part::Comment { line: 1 }), "{got:?}");
        assert_eq!(got[3], tag("p", &[], 1, None));
        assert!(matches!(got[4], Part::Error { .. }), "{got:?}");
        assert_eq!(got.len(), 5, "{got:?}");
    }
}
