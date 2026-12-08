//! A plugin's page as a browser builds it: html5ever, the tokenizer and the
//! tree builder of the WHATWG HTML standard, so tags, comments, character
//! references, raw text and the namespaces of `<svg>` and `<math>` (where a
//! `title` or a `style` holds markup, and a `meta` or an `img` breaks out
//! into the page) are what a browser reads. Vetting (dist/web.rs) and the
//! gate's policy (tehas-plugin, gate/csp.rs) both read a page through this.

use html5ever::tendril::StrTendril;
use html5ever::tokenizer::{
    BufferQueue, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
};
use html5ever::tree_builder::{
    ElementFlags, NodeOrText, QuirksMode, TreeBuilder, TreeBuilderOpts, TreeSink,
};
use html5ever::{Attribute, QualName, TokenizerResult};
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// What a page holds, each element in the order of the tree a browser
/// builds (a template's contents after the template), and each error of
/// the tokenizer. Text and the doctype are left out: no reader here needs
/// them but as an element's text.
#[derive(Debug, PartialEq, Eq)]
pub enum Part {
    /// An element: its name and its attributes, each name and value as a
    /// browser reads them (character references decoded, an SVG name in
    /// its case, a foreign attribute as `prefix:name`), whether it is an
    /// SVG or MathML element rather than an HTML one, the line of its tag,
    /// and, for a script, a style or an HTML element whose text is raw
    /// text, the text it holds.
    Tag {
        name: String,
        attrs: Vec<(String, String)>,
        foreign: bool,
        line: usize,
        body: Option<String>,
    },
    /// A comment, or what a browser reads as one (`<?`, `<!x`, `</ `).
    Comment { line: usize },
    /// A parse error of the tokenizer, which a browser recovers from in a
    /// way a reader would have to know: the first [`ERRORS_KEPT`] of a read.
    Error { why: String, line: usize },
    /// How many more errors the tokenizer met past the first
    /// [`ERRORS_KEPT`], which are counted and not kept.
    More { errors: usize },
    /// Elements nested deeper than 512, where a browser stops nesting: the
    /// line of the first. The page past it is not read, so a
    /// reader refuses the page.
    Deep { line: usize },
    /// More elements built than [`MOST_ELEMENTS`], more attributes given
    /// them or compared than [`MOST_ATTRIBUTES`], or more bytes of their
    /// names and values than [`MOST_ATTRIBUTE_BYTES`], those of the
    /// formatting the tree builder reconstructs and compares among them:
    /// the line where the read ran out. The page past it is not read, so a
    /// reader refuses the page.
    Large { line: usize },
    /// An element with more than [`MOST_ON_ONE`] attributes: the line of
    /// its tag. The page is not read, so a reader refuses the page.
    Wide { line: usize },
}

/// The most elements a read builds, the formatting the tree builder
/// reconstructs among them.
pub const MOST_ELEMENTS: usize = 65_536;

/// The most attributes a read gives its elements in all, and compares of
/// its formatting elements.
pub const MOST_ATTRIBUTES: usize = 262_144;

/// The most attributes of one element.
pub const MOST_ON_ONE: usize = 256;

/// The most bytes of attribute names and values a read gives its elements
/// in all, and compares of its formatting elements: each element the tree
/// builder makes, one it rebuilds or clones among them, holds a copy of
/// its attributes as the read gives them.
pub const MOST_ATTRIBUTE_BYTES: usize = 4 << 20;

/// The errors of the tokenizer a read keeps; past them it counts.
pub const ERRORS_KEPT: usize = 16;

/// How deep elements nest in a page that is read: a browser's own bound.
/// Past it the reader stops building, so no walk of its tree goes deeper.
const DEEPEST: usize = 512;

/// The HTML elements whose text a browser reads as raw text to their end
/// tag (`noscript` where scripting is on), and the script and the style of
/// any namespace: the elements whose text a `Part::Tag` holds.
const TEXT: [&str; 10] = [
    "script",
    "style",
    "xmp",
    "iframe",
    "noembed",
    "noframes",
    "noscript",
    "textarea",
    "title",
    "plaintext",
];

const HTML: &str = "http://www.w3.org/1999/xhtml";

/// What reads may still build: the elements, the attributes and the bytes
/// of attributes left of [`MOST_ELEMENTS`], [`MOST_ATTRIBUTES`] and
/// [`MOST_ATTRIBUTE_BYTES`]. Reads that share one share the bound, as
/// vetting's reads of a plugin's pages and of the pages in their
/// `srcdoc`s do.
#[derive(Debug)]
pub struct Budget {
    elements: Cell<usize>,
    attributes: Cell<usize>,
    bytes: Cell<usize>,
}

impl Default for Budget {
    fn default() -> Self {
        Budget {
            elements: Cell::new(MOST_ELEMENTS),
            attributes: Cell::new(MOST_ATTRIBUTES),
            bytes: Cell::new(MOST_ATTRIBUTE_BYTES),
        }
    }
}

thread_local! {
    static READS: Cell<usize> = const { Cell::new(0) };
}

/// How many reads of a page this thread has begun. The gate answers a
/// request with none, which a test holds.
pub fn reads() -> usize {
    READS.with(Cell::get)
}

/// The parts of `doc`, as a browser with scripting on (`scripting`) or off
/// builds it: with scripting off, a `<noscript>` holds markup.
pub fn parts(doc: &str, scripting: bool) -> Vec<Part> {
    parts_within(doc, scripting, &Budget::default())
}

/// The parts of `doc` as [`parts`] reads them, building no more than
/// `budget` has left, and taking what it builds from it. A tag with more
/// than [`MOST_ON_ONE`] attributes is found before the tokenizer reads the
/// page ([`widest`]); then the tree builder is fed no more once an element
/// is put deeper than [`DEEPEST`], once the budget runs out, or once an
/// `<html>` or `<body>` tag gives its element more than [`MOST_ON_ONE`]
/// attributes in all, and the tree is not walked past the last two. The
/// tokenizer's errors past the first [`ERRORS_KEPT`] are counted, not
/// kept. So what a read holds is bounded by the budget and its length:
/// the tokenizer's own check of a name given twice takes time as the
/// square of a tag's attributes, the tree builder rebuilds the formatting
/// elements still open (`<b>`, `<i>` and the like) for each paragraph,
/// hundreds an element, and each element it makes holds a copy of its
/// attributes, so their bytes are counted too.
pub fn parts_within(doc: &str, scripting: bool, budget: &Budget) -> Vec<Part> {
    READS.with(|r| r.set(r.get() + 1));
    if let Some(line) = widest(doc) {
        return vec![Part::Wide { line }];
    }
    let sink = Sink::default();
    sink.elements.set(budget.elements.get());
    sink.attributes.set(budget.attributes.get());
    sink.bytes.set(budget.bytes.get());
    let builder = TreeBuilder::new(
        sink,
        TreeBuilderOpts {
            scripting_enabled: scripting,
            ..TreeBuilderOpts::default()
        },
    );
    let tok = Tokenizer::new(
        Errors {
            inner: builder,
            said: RefCell::new(Vec::new()),
            more: Cell::new(0),
        },
        TokenizerOpts::default(),
    );
    let input = BufferQueue::default();
    input.push_back(StrTendril::from_slice(doc));
    // The tokenizer stops at a script's end and at a `<meta charset>`; a
    // page's text is already decoded, so both are read on past.
    while !matches!(tok.feed(&input), TokenizerResult::Done) {}
    tok.end();
    let sink = &tok.sink.inner.sink;
    budget.elements.set(sink.elements.get());
    budget.attributes.set(sink.attributes.get());
    budget.bytes.set(sink.bytes.get());
    let mut out = Vec::new();
    if let Some(line) = sink.wide.get() {
        out.push(Part::Wide { line });
    } else if let Some(line) = sink.large.get() {
        out.push(Part::Large { line });
    } else {
        let deep = walk(&sink.doc, &mut out);
        if let Some(line) = sink.deep.get().or(deep) {
            out.push(Part::Deep { line });
        }
    }
    out.extend(tok.sink.said.take());
    let more = tok.sink.more.get();
    if more > 0 {
        out.push(Part::More { errors: more });
    }
    out
}

/// Where an import map goes in `doc`, a byte offset: just after the
/// doctype, the `<html>` start tag and the `<head>` start tag that come
/// first, with comments and white space between them passed over, and
/// before any other tag or text, so the map is the page's first script.
/// The page is read by the tokenizer [`parts`] reads with, a character at
/// a time, so each place is where a browser's tokenizer ends that tag;
/// the read stops at the first token past them. A page that is not UTF-8
/// is read to its first byte that is not.
pub fn import_map_at(doc: &[u8]) -> usize {
    READS.with(|r| r.set(r.get() + 1));
    let text = match std::str::from_utf8(doc) {
        Ok(t) => t,
        Err(e) => std::str::from_utf8(&doc[..e.valid_up_to()]).unwrap_or_default(),
    };
    let tok = Tokenizer::new(Place::default(), TokenizerOpts::default());
    let input = BufferQueue::default();
    for (i, c) in text.char_indices() {
        tok.sink.end.set(i + c.len_utf8());
        input.push_back(StrTendril::from_char(c));
        while !matches!(tok.feed(&input), TokenizerResult::Done) {}
        if tok.sink.done.get() {
            break;
        }
    }
    tok.sink.at.get()
}

/// What [`import_map_at`] has read: the place so far, the end of the
/// character last fed, and whether the read is past the tags it places
/// after.
#[derive(Default)]
struct Place {
    at: Cell<usize>,
    end: Cell<usize>,
    done: Cell<bool>,
}

impl TokenSink for Place {
    type Handle = ();

    fn process_token(&self, token: Token, _line: u64) -> TokenSinkResult<()> {
        if self.done.get() {
            return TokenSinkResult::Continue;
        }
        match token {
            Token::ParseError(_) | Token::CommentToken(_) => {}
            Token::CharacterTokens(t) if t.chars().all(|c| c.is_ascii_whitespace()) => {}
            Token::DoctypeToken(_) => self.at.set(self.end.get()),
            Token::TagToken(t) if t.kind == TagKind::StartTag && &*t.name == "html" => {
                self.at.set(self.end.get());
            }
            Token::TagToken(t) if t.kind == TagKind::StartTag && &*t.name == "head" => {
                self.at.set(self.end.get());
                self.done.set(true);
            }
            _ => self.done.set(true),
        }
        TokenSinkResult::Continue
    }
}

/// Where the HTML standard's tokenizer is inside a tag, from its name to
/// its `>`.
#[derive(Clone, Copy)]
enum In {
    Open,
    EndOpen,
    Name,
    BeforeAttr,
    Attr,
    AfterAttr,
    BeforeValue,
    Double,
    Single,
    Unquoted,
    AfterQuoted,
    SelfClosing,
}

const STATES: usize = 12;

/// Where a tag in `state` is after the byte `c`, and whether `c` starts an
/// attribute's name; None: the tag has ended, or what began with `<` is no
/// tag. As the HTML standard's tokenizer reads a tag, a reconsumed byte
/// read again in the next state.
fn step(state: In, c: u8) -> Option<(In, bool)> {
    let space = matches!(c, b'\t' | b'\n' | b'\x0c' | b'\r' | b' ');
    Some(match state {
        In::Open if c.is_ascii_alphabetic() => (In::Name, false),
        In::Open if c == b'/' => (In::EndOpen, false),
        In::EndOpen if c.is_ascii_alphabetic() => (In::Name, false),
        In::Open | In::EndOpen => return None,
        _ if c == b'>' && !matches!(state, In::Double | In::Single) => return None,
        In::Name if space => (In::BeforeAttr, false),
        In::Name | In::AfterAttr | In::AfterQuoted | In::BeforeAttr | In::SelfClosing
            if c == b'/' =>
        {
            (In::SelfClosing, false)
        }
        In::Name => (In::Name, false),
        In::BeforeAttr | In::AfterQuoted | In::SelfClosing if space => (In::BeforeAttr, false),
        In::BeforeAttr | In::AfterQuoted | In::SelfClosing => (In::Attr, true),
        In::Attr if space => (In::AfterAttr, false),
        In::Attr | In::AfterAttr if c == b'=' => (In::BeforeValue, false),
        In::Attr if c == b'/' => (In::SelfClosing, false),
        In::Attr => (In::Attr, false),
        In::AfterAttr if space => (In::AfterAttr, false),
        In::AfterAttr => (In::Attr, true),
        In::BeforeValue if space => (In::BeforeValue, false),
        In::BeforeValue if c == b'"' => (In::Double, false),
        In::BeforeValue if c == b'\'' => (In::Single, false),
        In::BeforeValue => (In::Unquoted, false),
        In::Unquoted if space => (In::BeforeAttr, false),
        In::Unquoted => (In::Unquoted, false),
        In::Double if c == b'"' => (In::AfterQuoted, false),
        In::Single if c == b'\'' => (In::AfterQuoted, false),
        In::Double => (In::Double, false),
        In::Single => (In::Single, false),
    })
}

/// The line of a tag of `doc` with more than [`MOST_ON_ONE`] attributes,
/// if one is, read before the tokenizer reads the page. Every `<` is read
/// as the start of a tag, whatever the tokenizer reads it as (text, a
/// comment, an attribute's value), with the tokenizer's states from the
/// tag's name to its `>`, so every tag the tokenizer reads is counted as
/// it counts it, names given twice among them, and more tags besides.
/// Starts in the same state at the same byte go on as one, with the larger
/// count, so the read takes time linear in the page's length.
fn widest(doc: &str) -> Option<usize> {
    let mut at: [Option<(usize, usize)>; STATES] = [None; STATES];
    let mut line = 1;
    let mut cr = false;
    for &c in doc.as_bytes() {
        let mut next: [Option<(usize, usize)>; STATES] = [None; STATES];
        for (i, from) in at.iter().enumerate() {
            let Some((count, start)) = *from else {
                continue;
            };
            let Some((to, starts)) = step(STATE_OF[i], c) else {
                continue;
            };
            let count = count + usize::from(starts);
            if count > MOST_ON_ONE {
                return Some(start);
            }
            let slot = &mut next[to as usize];
            if slot.is_none_or(|(n, _)| n < count) {
                *slot = Some((count, start));
            }
        }
        if c == b'\n' && !cr || c == b'\r' {
            line += 1;
        }
        cr = c == b'\r';
        if c == b'<' {
            next[In::Open as usize] = Some((0, line));
        }
        at = next;
    }
    None
}

const STATE_OF: [In; STATES] = [
    In::Open,
    In::EndOpen,
    In::Name,
    In::BeforeAttr,
    In::Attr,
    In::AfterAttr,
    In::BeforeValue,
    In::Double,
    In::Single,
    In::Unquoted,
    In::AfterQuoted,
    In::SelfClosing,
];

/// The parts of `doc`'s descendants, in the order of the tree, into `out`,
/// with no recursion; the line of the first element deeper than
/// [`DEEPEST`], if one is.
fn walk(doc: &Handle, out: &mut Vec<Part>) -> Option<usize> {
    let mut deep = None;
    let mut todo: Vec<(Handle, usize)> = kids(doc).into_iter().rev().map(|c| (c, 1)).collect();
    while let Some((child, depth)) = todo.pop() {
        match &child.kind {
            Kind::Element {
                name,
                attrs,
                line,
                contents,
                ..
            } => {
                if depth > DEEPEST {
                    deep = deep.or(Some(*line));
                }
                let local = name.local.to_string();
                let html = &*name.ns == HTML;
                let text = TEXT.contains(&local.as_str())
                    && (html || local == "script" || local == "style");
                let below = kids(&child);
                let body = text.then(|| {
                    below
                        .iter()
                        .filter_map(|c| match &c.kind {
                            Kind::Text(t) => Some(t.borrow().clone()),
                            _ => None,
                        })
                        .collect()
                });
                out.push(Part::Tag {
                    name: local,
                    attrs: attrs
                        .borrow()
                        .iter()
                        .map(|a| {
                            let n = match &a.name.prefix {
                                Some(p) => format!("{p}:{}", a.name.local),
                                None => a.name.local.to_string(),
                            };
                            (n, a.value.to_string())
                        })
                        .collect(),
                    foreign: !html,
                    line: *line,
                    body,
                });
                // The children first, then a template's contents.
                if let Some(c) = contents {
                    todo.extend(kids(c).into_iter().rev().map(|k| (k, depth + 1)));
                }
                todo.extend(below.into_iter().rev().map(|k| (k, depth + 1)));
            }
            Kind::Comment { line } => out.push(Part::Comment { line: *line }),
            Kind::Document | Kind::Text(_) | Kind::Other => {}
        }
    }
    deep
}

/// The children of `node`, in order.
fn kids(node: &Handle) -> Vec<Handle> {
    let mut out = Vec::new();
    let mut at = node.first.borrow().clone();
    while let Some(c) = at {
        at = c.next.borrow().clone();
        out.push(c);
    }
    out
}

/// The tokenizer's own errors, said apart from the tree builder's: the
/// tree is what a browser builds, recovering, and a tokenizer's error is
/// where the markup is not what it looks like. Once an element is nested
/// past [`DEEPEST`], or the read has built all it may, no more tokens
/// reach the tree builder.
struct Errors {
    inner: TreeBuilder<Handle, Sink>,
    said: RefCell<Vec<Part>>,
    /// The errors past the first [`ERRORS_KEPT`].
    more: Cell<usize>,
}

impl TokenSink for Errors {
    type Handle = Handle;

    fn process_token(&self, token: Token, line: u64) -> TokenSinkResult<Handle> {
        if let Token::ParseError(why) = token {
            let mut said = self.said.borrow_mut();
            if said.len() < ERRORS_KEPT {
                said.push(Part::Error {
                    why: why.into_owned(),
                    line: usize::try_from(line).unwrap_or(usize::MAX),
                });
            } else {
                self.more.set(self.more.get() + 1);
            }
            return TokenSinkResult::Continue;
        }
        let sink = &self.inner.sink;
        let stopped =
            || sink.deep.get().is_some() || sink.large.get().is_some() || sink.wide.get().is_some();
        if stopped() {
            return TokenSinkResult::Continue;
        }
        if let Token::TagToken(tag) = &token {
            let at = FORMATTING.iter().position(|n| **n == *tag.name);
            if let (TagKind::StartTag, Some(at)) = (tag.kind, at) {
                // The tree builder compares a formatting element with each
                // of its name in its list (the HTML standard's Noah's Ark
                // clause), copying and sorting both lists of attributes:
                // that work is taken from the budget of attributes and of
                // their bytes, as if each list were built again.
                let (cost, bytes) = sink.compared(at, tag.attrs.len(), size(&tag.attrs));
                sink.set_current_line(line);
                sink.spend(0, cost, bytes);
                if stopped() {
                    return TokenSinkResult::Continue;
                }
            }
        }
        self.inner.process_token(token, line)
    }

    fn end(&self) {
        self.inner.end();
    }

    fn adjusted_current_node_present_but_not_in_html_namespace(&self) -> bool {
        self.inner
            .adjusted_current_node_present_but_not_in_html_namespace()
    }
}

/// The elements the HTML standard calls formatting: a list of them stays
/// open past their end, and each new one is compared with those of its
/// name in it.
const FORMATTING: [&str; 14] = [
    "a", "b", "big", "code", "em", "font", "i", "nobr", "s", "small", "strike", "strong", "tt", "u",
];

type Handle = Rc<Node>;

/// A node of the tree, its children a list linked through `next` (held)
/// and `prev` (weak), so a node goes in before its sibling, or out, in
/// constant time. A node is freed with no recursion (its `Drop`).
struct Node {
    kind: Kind,
    parent: RefCell<Weak<Node>>,
    first: RefCell<Option<Handle>>,
    last: RefCell<Weak<Node>>,
    next: RefCell<Option<Handle>>,
    prev: RefCell<Weak<Node>>,
    /// How deep the node was put, from the document's 0: a template's
    /// contents as deep as the template.
    depth: Cell<usize>,
}

impl Drop for Node {
    fn drop(&mut self) {
        let mut todo: Vec<Handle> = Vec::new();
        let take = |n: &mut Node, todo: &mut Vec<Handle>| {
            todo.extend(n.first.get_mut().take());
            todo.extend(n.next.get_mut().take());
            if let Kind::Element { contents, .. } = &mut n.kind {
                todo.extend(contents.take());
            }
        };
        take(self, &mut todo);
        while let Some(h) = todo.pop() {
            if let Ok(mut n) = Rc::try_unwrap(h) {
                take(&mut n, &mut todo);
            }
        }
    }
}

enum Kind {
    Document,
    Element {
        name: QualName,
        attrs: RefCell<Vec<Attribute>>,
        line: usize,
        /// A template's contents.
        contents: Option<Handle>,
        /// A MathML `annotation-xml` that holds HTML.
        integration: bool,
    },
    Text(RefCell<String>),
    Comment {
        line: usize,
    },
    Other,
}

fn node(kind: Kind) -> Handle {
    Rc::new(Node {
        kind,
        parent: RefCell::new(Weak::new()),
        first: RefCell::new(None),
        last: RefCell::new(Weak::new()),
        next: RefCell::new(None),
        prev: RefCell::new(Weak::new()),
        depth: Cell::new(0),
    })
}

fn weak(n: Option<&Handle>) -> Weak<Node> {
    n.map_or_else(Weak::new, Rc::downgrade)
}

/// The bytes of attributes' names and values, as a read copies them.
fn size(attrs: &[Attribute]) -> usize {
    attrs
        .iter()
        .map(|a| {
            a.name.prefix.as_ref().map_or(0, |p| p.len() + 1) + a.name.local.len() + a.value.len()
        })
        .sum()
}

/// The tree a browser builds, as html5ever's tree builder asks for it.
struct Sink {
    doc: Handle,
    line: Cell<usize>,
    /// The line of the first element put deeper than [`DEEPEST`].
    deep: Cell<Option<usize>>,
    /// The elements and the attributes the read may still build.
    elements: Cell<usize>,
    attributes: Cell<usize>,
    bytes: Cell<usize>,
    /// The line where the read ran out of any.
    large: Cell<Option<usize>>,
    /// The line of a tag that gave its element more than [`MOST_ON_ONE`]
    /// attributes in all.
    wide: Cell<Option<usize>>,
    /// The elements of each formatting name built that the tree builder
    /// may still hold.
    formatting: RefCell<[Vec<Weak<Node>>; FORMATTING.len()]>,
    /// The name asked of a node that is no element, which the builder
    /// never asks.
    none: QualName,
}

impl Default for Sink {
    fn default() -> Self {
        Sink {
            doc: node(Kind::Document),
            line: Cell::new(1),
            deep: Cell::new(None),
            elements: Cell::new(MOST_ELEMENTS),
            attributes: Cell::new(MOST_ATTRIBUTES),
            bytes: Cell::new(MOST_ATTRIBUTE_BYTES),
            large: Cell::new(None),
            wide: Cell::new(None),
            formatting: RefCell::new(Default::default()),
            none: QualName::new(None, "".into(), "".into()),
        }
    }
}

impl Sink {
    /// Takes `elements`, `attributes` and `bytes` of attributes from what
    /// the read may still build; once any runs out, says where.
    fn spend(&self, elements: usize, attributes: usize, bytes: usize) {
        match (
            self.elements.get().checked_sub(elements),
            self.attributes.get().checked_sub(attributes),
            self.bytes.get().checked_sub(bytes),
        ) {
            (Some(e), Some(a), Some(b)) => {
                self.elements.set(e);
                self.attributes.set(a);
                self.bytes.set(b);
            }
            _ => {
                if self.large.get().is_none() {
                    self.large.set(Some(self.line.get()));
                }
            }
        }
    }

    /// The work of the tree builder's comparing a new element of the
    /// `at`th formatting name, of `adding` attributes of `adding_bytes`,
    /// with each it holds of the name, open or in its list of formatting
    /// elements: both lists of attributes and one more, and both lists'
    /// bytes, for each place it holds one. What holds
    /// an element is the tree (one link, while it has a parent) and the
    /// tree builder, so the tree builder holds it as often as its count of
    /// holders less that link; one it holds no more it never holds again.
    fn compared(&self, at: usize, adding: usize, adding_bytes: usize) -> (usize, usize) {
        let mut cost = 0;
        let mut bytes = 0;
        self.formatting.borrow_mut()[at].retain(|w| {
            let Some(n) = w.upgrade() else { return false };
            let linked = usize::from(n.parent.borrow().upgrade().is_some());
            // Less the one just taken here.
            let held = Rc::strong_count(&n).saturating_sub(1 + linked);
            if let Kind::Element { attrs, .. } = &n.kind {
                let attrs = attrs.borrow();
                cost += held * (adding + attrs.len() + 1);
                bytes += held * (adding_bytes + size(&attrs));
            }
            held > 0
        });
        (cost, bytes)
    }

    /// `target` out of its parent's children.
    fn detach(target: &Handle) {
        let Some(parent) = target.parent.replace(Weak::new()).upgrade() else {
            return;
        };
        let prev = target.prev.replace(Weak::new()).upgrade();
        let next = target.next.borrow_mut().take();
        match &next {
            Some(n) => *n.prev.borrow_mut() = weak(prev.as_ref()),
            None => *parent.last.borrow_mut() = weak(prev.as_ref()),
        }
        match prev {
            Some(p) => *p.next.borrow_mut() = next,
            None => *parent.first.borrow_mut() = next,
        }
    }

    /// `child` as a child of `parent`, just before `before` or last: text
    /// joins a text node just before it.
    fn insert(&self, parent: &Handle, before: Option<&Handle>, child: NodeOrText<Handle>) {
        let prev_of = || match before {
            Some(b) => b.prev.borrow().upgrade(),
            None => parent.last.borrow().upgrade(),
        };
        let new = match child {
            NodeOrText::AppendText(t) => {
                if let Some(p) = prev_of() {
                    if let Kind::Text(s) = &p.kind {
                        s.borrow_mut().push_str(&t);
                        return;
                    }
                }
                node(Kind::Text(RefCell::new(t.to_string())))
            }
            NodeOrText::AppendNode(n) => {
                Self::detach(&n);
                n
            }
        };
        let prev = prev_of();
        *new.parent.borrow_mut() = Rc::downgrade(parent);
        *new.prev.borrow_mut() = weak(prev.as_ref());
        *new.next.borrow_mut() = before.cloned();
        match before {
            Some(b) => *b.prev.borrow_mut() = Rc::downgrade(&new),
            None => *parent.last.borrow_mut() = Rc::downgrade(&new),
        }
        let depth = parent.depth.get() + 1;
        new.depth.set(depth);
        if let Kind::Element { line, contents, .. } = &new.kind {
            if let Some(c) = contents {
                c.depth.set(depth);
            }
            if depth > DEEPEST && self.deep.get().is_none() {
                self.deep.set(Some(*line));
            }
        }
        match prev {
            Some(p) => *p.next.borrow_mut() = Some(new),
            None => *parent.first.borrow_mut() = Some(new),
        }
    }
}

impl TreeSink for Sink {
    type Handle = Handle;
    type Output = Self;
    type ElemName<'a> = &'a QualName;

    fn finish(self) -> Self {
        self
    }

    fn parse_error(&self, _msg: Cow<'static, str>) {}

    fn get_document(&self) -> Handle {
        self.doc.clone()
    }

    fn elem_name<'a>(&'a self, target: &'a Handle) -> &'a QualName {
        match &target.kind {
            Kind::Element { name, .. } => name,
            _ => &self.none,
        }
    }

    fn create_element(&self, name: QualName, attrs: Vec<Attribute>, flags: ElementFlags) -> Handle {
        self.spend(1, attrs.len(), size(&attrs));
        let at = (&*name.ns == HTML)
            .then(|| FORMATTING.iter().position(|n| **n == *name.local))
            .flatten();
        let new = node(Kind::Element {
            name,
            attrs: RefCell::new(attrs),
            line: self.line.get(),
            contents: flags.template.then(|| node(Kind::Document)),
            integration: flags.mathml_annotation_xml_integration_point,
        });
        if let Some(at) = at {
            self.formatting.borrow_mut()[at].push(Rc::downgrade(&new));
        }
        new
    }

    fn create_comment(&self, _text: StrTendril) -> Handle {
        node(Kind::Comment {
            line: self.line.get(),
        })
    }

    fn create_pi(&self, _target: StrTendril, _data: StrTendril) -> Handle {
        node(Kind::Other)
    }

    fn append(&self, parent: &Handle, child: NodeOrText<Handle>) {
        self.insert(parent, None, child);
    }

    fn append_based_on_parent_node(
        &self,
        element: &Handle,
        prev_element: &Handle,
        child: NodeOrText<Handle>,
    ) {
        if element.parent.borrow().upgrade().is_some() {
            self.append_before_sibling(element, child);
        } else {
            self.append(prev_element, child);
        }
    }

    fn append_doctype_to_document(&self, _: StrTendril, _: StrTendril, _: StrTendril) {}

    fn get_template_contents(&self, target: &Handle) -> Handle {
        match &target.kind {
            Kind::Element {
                contents: Some(c), ..
            } => c.clone(),
            _ => target.clone(),
        }
    }

    fn same_node(&self, x: &Handle, y: &Handle) -> bool {
        Rc::ptr_eq(x, y)
    }

    fn set_quirks_mode(&self, _mode: QuirksMode) {}

    fn append_before_sibling(&self, sibling: &Handle, new_node: NodeOrText<Handle>) {
        let Some(parent) = sibling.parent.borrow().upgrade() else {
            return;
        };
        self.insert(&parent, Some(sibling), new_node);
    }

    /// An `<html>` or a `<body>` tag's attributes its element lacks: each
    /// is taken from the budget, its bytes too, and an element given more
    /// than [`MOST_ON_ONE`] in all is said.
    fn add_attrs_if_missing(&self, target: &Handle, attrs: Vec<Attribute>) {
        self.spend(0, attrs.len(), size(&attrs));
        if let Kind::Element { attrs: have, .. } = &target.kind {
            let mut have = have.borrow_mut();
            for a in attrs {
                if !have.iter().any(|h| h.name == a.name) {
                    have.push(a);
                }
            }
            if have.len() > MOST_ON_ONE && self.wide.get().is_none() {
                self.wide.set(Some(self.line.get()));
            }
        }
    }

    fn remove_from_parent(&self, target: &Handle) {
        Self::detach(target);
    }

    fn reparent_children(&self, node: &Handle, new_parent: &Handle) {
        loop {
            let first = node.first.borrow().clone();
            let Some(c) = first else { break };
            self.insert(new_parent, None, NodeOrText::AppendNode(c));
        }
    }

    fn is_mathml_annotation_xml_integration_point(&self, handle: &Handle) -> bool {
        matches!(
            handle.kind,
            Kind::Element {
                integration: true,
                ..
            }
        )
    }

    fn set_current_line(&self, line: u64) {
        self.line.set(usize::try_from(line).unwrap_or(usize::MAX));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The import map's place is where the tokenizer ends each tag: a `>`
    /// in a quoted value ends none, text ends the head's start, and a
    /// page that is not UTF-8 is read to its first byte that is not.
    #[test]
    fn the_import_map_goes_where_the_tokenizer_ends_the_first_tags() {
        for (doc, at) in [
            (&b""[..], 0),
            (b"<p>x", 0),
            (b"<!doctype html>\n<html>\n<head>\n<p>", 29),
            (b"<html title='>'><head title=\"<p>\">", 34),
            (b"<html><!-- <p> -->\n<head>", 25),
            (b"<html>x<head>", 6),
            (b"<html></head><head>", 6),
            (b"<html>\xff<head>", 6),
            (b"<!doctype html", 0),
        ] {
            assert_eq!(import_map_at(doc), at, "{:?}", String::from_utf8_lossy(doc));
        }
    }

    fn tag(name: &str, attrs: &[(&str, &str)], line: usize, body: Option<&str>) -> Part {
        Part::Tag {
            name: name.into(),
            attrs: attrs
                .iter()
                .map(|(n, v)| (n.to_string(), v.to_string()))
                .collect(),
            foreign: false,
            line,
            body: body.map(String::from),
        }
    }

    /// An SVG or MathML element's part.
    fn fx(name: &str, attrs: &[(&str, &str)], line: usize, body: Option<&str>) -> Part {
        match tag(name, attrs, line, body) {
            Part::Tag {
                name,
                attrs,
                line,
                body,
                ..
            } => Part::Tag {
                name,
                attrs,
                foreign: true,
                line,
                body,
            },
            other => other,
        }
    }

    fn tags(doc: &str) -> Vec<Part> {
        parts(doc, true)
            .into_iter()
            .filter(|p| matches!(p, Part::Tag { name, .. } if !["html", "head", "body"].contains(&name.as_str())))
            .collect()
    }

    #[test]
    fn tags_are_read_as_a_browser_reads_them() {
        assert_eq!(
            tags("<!doctype html>\n<A HREF=\"x&amp;y\" title=a>t</a>\n<img src=&#97;.png />"),
            [
                tag("a", &[("href", "x&y"), ("title", "a")], 2, None),
                tag("img", &[("src", "a.png")], 3, None),
            ]
        );
    }

    #[test]
    fn a_raw_text_element_holds_its_text_to_its_end_tag() {
        assert_eq!(
            tags("<script type=module>a<b</scripty></script >\n<textarea>&lt;<!--</textarea>"),
            [
                tag("script", &[("type", "module")], 1, Some("a<b</scripty>")),
                tag("textarea", &[], 2, Some("<<!--")),
            ]
        );
        assert_eq!(
            tags("<style>a{}</style><title>x"),
            [
                tag("style", &[], 1, Some("a{}")),
                tag("title", &[], 1, Some("x")),
            ]
        );
    }

    /// Inside `<svg>` and `<math>` a `title` holds markup, a `style` its
    /// text with references decoded, and a `meta` breaks out into the page.
    #[test]
    fn foreign_content_is_built_as_a_browser_builds_it() {
        assert_eq!(
            tags("<svg><title><meta http-equiv=refresh></title></svg>"),
            [
                fx("svg", &[], 1, None),
                fx("title", &[], 1, None),
                tag("meta", &[("http-equiv", "refresh")], 1, None),
            ]
        );
        assert_eq!(
            tags("<svg><style>a&amp;b</style></svg>"),
            [fx("svg", &[], 1, None), fx("style", &[], 1, Some("a&b"))]
        );
        assert_eq!(
            tags("<svg><a xlink:href=x onclick=y /><foreignObject><p>x</p></foreignObject></svg>"),
            [
                fx("svg", &[], 1, None),
                fx("a", &[("xlink:href", "x"), ("onclick", "y")], 1, None),
                fx("foreignObject", &[], 1, None),
                tag("p", &[], 1, None),
            ]
        );
        assert_eq!(
            tags("<math><title><img src=x></title></math>"),
            [
                fx("math", &[], 1, None),
                fx("title", &[], 1, None),
                tag("img", &[("src", "x")], 1, None),
            ]
        );
    }

    /// A template's contents are read, and with scripting off a
    /// `<noscript>` holds markup.
    #[test]
    fn a_template_and_noscript_are_read() {
        assert_eq!(
            tags("<template><img src=x onerror=y></template>"),
            [
                tag("template", &[], 1, None),
                tag("img", &[("src", "x"), ("onerror", "y")], 1, None),
            ]
        );
        let off: Vec<Part> = parts("<body><noscript><img src=x></noscript>", false)
            .into_iter()
            .filter(|p| matches!(p, Part::Tag { name, .. } if name == "img"))
            .collect();
        assert_eq!(off, [tag("img", &[("src", "x")], 1, None)]);
        assert_eq!(
            tags("<body><noscript><img src=x></noscript>"),
            [tag("noscript", &[], 1, Some("<img src=x>"))]
        );
    }

    /// A `<meta charset>` and a script's end, where the tokenizer stops
    /// to ask its caller, are read on past.
    #[test]
    fn a_page_is_read_past_a_charset_and_a_script() {
        assert_eq!(
            tags("<head><meta charset=utf-8><title>t</title><script>a()</script></head><p>x"),
            [
                tag("meta", &[("charset", "utf-8")], 1, None),
                tag("title", &[], 1, Some("t")),
                tag("script", &[], 1, Some("a()")),
                tag("p", &[], 1, None),
            ]
        );
    }

    #[test]
    fn comments_and_errors_are_said() {
        let got = parts("<!-- a --><? b ><p>a</p><1 x>", true);
        let comments = got
            .iter()
            .filter(|p| matches!(p, Part::Comment { line: 1 }))
            .count();
        let errors = got
            .iter()
            .filter(|p| matches!(p, Part::Error { .. }))
            .count();
        assert_eq!((comments, errors), (2, 2), "{got:?}");
    }

    /// A page nested past 512 levels is said to be, once, at its first
    /// element that deep; the tree is built and freed with no recursion, on
    /// a thread of the default 2 MiB stack, and no deeper than that.
    #[test]
    fn a_page_nested_past_512_levels_is_said() {
        let at = |n: usize| {
            let doc = format!("<p>\n{}", "<div>".repeat(n));
            std::thread::Builder::new()
                .stack_size(2 << 20)
                .spawn(move || {
                    let got = parts(&doc, true);
                    let deep: Vec<&Part> = got
                        .iter()
                        .filter(|p| matches!(p, Part::Deep { .. }))
                        .collect();
                    let tags = got.iter().filter(|p| matches!(p, Part::Tag { .. })).count();
                    (format!("{deep:?}"), tags)
                })
                .unwrap()
                .join()
                .unwrap()
        };
        // html and body are two levels, so 510 divs are the deepest read.
        assert_eq!(at(510), ("[]".to_string(), 514));
        assert_eq!(at(511), ("[Deep { line: 2 }]".to_string(), 515));
        let (deep, tags) = at(50_000);
        assert_eq!(deep, "[Deep { line: 2 }]");
        assert!(tags < 600, "{tags}");
    }

    fn said(got: &[Part]) -> Vec<String> {
        got.iter()
            .filter(|p| {
                matches!(
                    p,
                    Part::Deep { .. } | Part::Large { .. } | Part::Wide { .. }
                )
            })
            .map(|p| format!("{p:?}"))
            .collect()
    }

    /// A read builds at most 65536 elements, those the tree builder
    /// builds again for the formatting it reconstructs among them: one
    /// more is said, at its line, and the page past it is not built.
    #[test]
    fn a_page_that_builds_more_than_65536_elements_is_said() {
        // html, head and body, then the breaks.
        let at = |n: usize| said(&parts(&format!("<p>\n{}", "<br>".repeat(n)), true));
        assert!(at(65_532).is_empty(), "{:?}", at(65_532));
        assert_eq!(at(65_533), ["Large { line: 2 }"]);
        // 505 bold elements, each its own, reopened by every paragraph.
        let mut doc = String::from("<!doctype html><title>x</title><p>");
        for i in 0..505 {
            doc.push_str(&format!("<b c{i}>"));
        }
        doc.push_str("</p>");
        doc.push_str(&"<p>x</p>".repeat(200));
        assert_eq!(said(&parts(&doc, true)), ["Large { line: 1 }"]);
    }

    /// A read gives an element at most 262144 attributes in all, those of
    /// the formatting it reconstructs among them.
    #[test]
    fn a_page_that_builds_more_than_262144_attributes_is_said() {
        let mut doc = String::from("<!doctype html><title>x</title><p>");
        for i in 0..64 {
            doc.push_str(&format!("<b c{i}"));
            for a in 0..255 {
                doc.push_str(&format!(" a{a}"));
            }
            doc.push('>');
        }
        doc.push_str("</p>");
        doc.push_str(&"<p>x</p>".repeat(20));
        assert_eq!(said(&parts(&doc, true)), ["Large { line: 1 }"]);
    }

    /// A read gives its elements at most 4 MiB of attribute names and
    /// values in all, those of the formatting it rebuilds and clones among
    /// them, each a copy of the attributes as the read gives them: the
    /// seventh review's page, one bold element with an attribute of 256
    /// KiB rebuilt for every paragraph, is said once its copies pass it.
    #[test]
    fn a_page_that_copies_more_than_4_mib_of_attributes_is_said() {
        let page = |n: usize| {
            format!(
                "<!doctype html><title>x</title><p><b x=\"{}\"></p>{}",
                "A".repeat(262_144),
                "<p>x</p>".repeat(n)
            )
        };
        // The bold element and its copies, 262,145 bytes each: 15 fit, a
        // 16th does not.
        assert!(said(&parts(&page(14), true)).is_empty());
        assert_eq!(said(&parts(&page(15), true)), ["Large { line: 1 }"]);
        // One budget for every read that shares it.
        let budget = Budget::default();
        assert!(said(&parts_within(&page(7), true, &budget)).is_empty());
        assert_eq!(
            said(&parts_within(&page(7), true, &budget)),
            ["Large { line: 1 }"]
        );
    }

    /// The tokenizer's errors past the first 16 are counted, not kept: a
    /// page of NUL bytes holds no string for each.
    #[test]
    fn errors_past_the_first_16_are_counted() {
        let got = parts(&format!("<p>{}", "\0".repeat(1000)), true);
        let errors = got
            .iter()
            .filter(|p| matches!(p, Part::Error { .. }))
            .count();
        assert_eq!(errors, ERRORS_KEPT);
        assert_eq!(got.last(), Some(&Part::More { errors: 984 }));
        let few = parts(&format!("<p>{}", "\0".repeat(16)), true);
        assert!(!few.iter().any(|p| matches!(p, Part::More { .. })));
    }

    /// Each read of a page is counted on its thread.
    #[test]
    fn a_read_is_counted_on_its_thread() {
        let before = reads();
        parts("<p>x</p>", true);
        parts_within("<p>x</p>", false, &Budget::default());
        assert_eq!(reads(), before + 2);
    }

    /// A tag with more than 256 attributes is said before the tokenizer
    /// reads it, and so is an `<html>` or a `<body>` that more tags give
    /// more than 256 attributes in all.
    #[test]
    fn a_tag_with_more_than_256_attributes_is_said() {
        let tag = |n: usize| {
            let names: Vec<String> = (0..n).map(|i| format!("a{i}")).collect();
            format!("<div {}>", names.join(" "))
        };
        assert!(said(&parts(&format!("<p>\n{}", tag(256)), true)).is_empty());
        assert_eq!(
            said(&parts(&format!("<p>\n{}", tag(257)), true)),
            ["Wide { line: 2 }"]
        );
        // Quoted, unquoted and empty values, a slash, and a name a quote
        // ends: each starts an attribute the tokenizer reads.
        let mixed: String = (0..86)
            .map(|i| format!("b{i}=\"x\"c{i}='y'/d{i}=z "))
            .collect();
        assert_eq!(
            said(&parts(&format!("<div {mixed}>"), true)),
            ["Wide { line: 1 }"]
        );
        // A tag a script's text seems to start does not hide the real one
        // the script's end lets the tokenizer read.
        let hidden = format!("<script>let a = '<i x=\"';</script>\n{}\"", tag(300));
        assert_eq!(said(&parts(&hidden, true)), ["Wide { line: 2 }"]);
        let half = |p: &str| {
            let names: Vec<String> = (0..200).map(|i| format!("{p}{i}")).collect();
            names.join(" ")
        };
        assert_eq!(
            said(&parts(
                &format!("<html {}><html {}>", half("a"), half("b")),
                true
            )),
            ["Wide { line: 1 }"]
        );
    }

    /// A template's contents count as deep as the template.
    #[test]
    fn a_template_does_not_reset_the_depth() {
        let doc = format!("{}<template>{}", "<div>".repeat(300), "<div>".repeat(300));
        assert!(parts(&doc, true)
            .iter()
            .any(|p| matches!(p, Part::Deep { line: 1 })));
    }
}
