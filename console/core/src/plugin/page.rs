//! A plugin's page as a browser builds it: html5ever, the tokenizer and the
//! tree builder of the WHATWG HTML standard, so tags, comments, character
//! references, raw text and the namespaces of `<svg>` and `<math>` (where a
//! `title` or a `style` holds markup, and a `meta` or an `img` breaks out
//! into the page) are what a browser reads. Vetting (dist/web.rs) and the
//! gate's policy (tehas-plugin, gate/csp.rs) both read a page through this.

use html5ever::tendril::StrTendril;
use html5ever::tokenizer::{
    BufferQueue, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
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
    /// its case, a foreign attribute as `prefix:name`), the line of its
    /// tag, and, for a script, a style or an HTML element whose text is
    /// raw text, the text it holds.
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

/// The parts of `doc`, as a browser with scripting on (`scripting`) or off
/// builds it: with scripting off, a `<noscript>` holds markup.
pub fn parts(doc: &str, scripting: bool) -> Vec<Part> {
    let builder = TreeBuilder::new(
        Sink::default(),
        TreeBuilderOpts {
            scripting_enabled: scripting,
            ..TreeBuilderOpts::default()
        },
    );
    let tok = Tokenizer::new(
        Errors {
            inner: builder,
            said: RefCell::new(Vec::new()),
        },
        TokenizerOpts::default(),
    );
    let input = BufferQueue::default();
    input.push_back(StrTendril::from_slice(doc));
    // The tokenizer stops at a script's end and at a `<meta charset>`; a
    // page's text is already decoded, so both are read on past.
    while !matches!(tok.feed(&input), TokenizerResult::Done) {}
    tok.end();
    let mut out = Vec::new();
    walk(&tok.sink.inner.sink.doc, &mut out);
    out.extend(tok.sink.said.into_inner());
    out
}

/// The parts of `node`'s children, in order, into `out`.
fn walk(node: &Handle, out: &mut Vec<Part>) {
    for child in node.children.borrow().iter() {
        match &child.kind {
            Kind::Element {
                name,
                attrs,
                line,
                contents,
                ..
            } => {
                let local = name.local.to_string();
                let text = TEXT.contains(&local.as_str())
                    && (&*name.ns == HTML || local == "script" || local == "style");
                let body = text.then(|| {
                    child
                        .children
                        .borrow()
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
                    line: *line,
                    body,
                });
                walk(child, out);
                if let Some(c) = contents {
                    walk(c, out);
                }
            }
            Kind::Comment { line } => out.push(Part::Comment { line: *line }),
            Kind::Document | Kind::Text(_) | Kind::Other => {}
        }
    }
}

/// The tokenizer's own errors, said apart from the tree builder's: the
/// tree is what a browser builds, recovering, and a tokenizer's error is
/// where the markup is not what it looks like.
struct Errors {
    inner: TreeBuilder<Handle, Sink>,
    said: RefCell<Vec<Part>>,
}

impl TokenSink for Errors {
    type Handle = Handle;

    fn process_token(&self, token: Token, line: u64) -> TokenSinkResult<Handle> {
        if let Token::ParseError(why) = token {
            self.said.borrow_mut().push(Part::Error {
                why: why.into_owned(),
                line: usize::try_from(line).unwrap_or(usize::MAX),
            });
            return TokenSinkResult::Continue;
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

type Handle = Rc<Node>;

struct Node {
    kind: Kind,
    parent: RefCell<Weak<Node>>,
    children: RefCell<Vec<Handle>>,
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
        children: RefCell::new(Vec::new()),
    })
}

/// The tree a browser builds, as html5ever's tree builder asks for it.
struct Sink {
    doc: Handle,
    line: Cell<usize>,
    /// The name asked of a node that is no element, which the builder
    /// never asks.
    none: QualName,
}

impl Default for Sink {
    fn default() -> Self {
        Sink {
            doc: node(Kind::Document),
            line: Cell::new(1),
            none: QualName::new(None, "".into(), "".into()),
        }
    }
}

impl Sink {
    fn detach(target: &Handle) {
        let parent = target.parent.replace(Weak::new()).upgrade();
        if let Some(parent) = parent {
            parent
                .children
                .borrow_mut()
                .retain(|c| !Rc::ptr_eq(c, target));
        }
    }

    /// `child` as a node: text joins a text node just before `at` in
    /// `parent`'s children.
    fn insert(parent: &Handle, at: usize, child: NodeOrText<Handle>) {
        let new = match child {
            NodeOrText::AppendText(t) => {
                if let Some(prev) = at.checked_sub(1) {
                    if let Kind::Text(s) = &parent.children.borrow()[prev].kind {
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
        *new.parent.borrow_mut() = Rc::downgrade(parent);
        let mut children = parent.children.borrow_mut();
        let at = at.min(children.len());
        children.insert(at, new);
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
        node(Kind::Element {
            name,
            attrs: RefCell::new(attrs),
            line: self.line.get(),
            contents: flags.template.then(|| node(Kind::Document)),
            integration: flags.mathml_annotation_xml_integration_point,
        })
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
        let at = parent.children.borrow().len();
        Self::insert(parent, at, child);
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
        let at = parent
            .children
            .borrow()
            .iter()
            .position(|c| Rc::ptr_eq(c, sibling))
            .unwrap_or(0);
        Self::insert(&parent, at, new_node);
    }

    fn add_attrs_if_missing(&self, target: &Handle, attrs: Vec<Attribute>) {
        if let Kind::Element { attrs: have, .. } = &target.kind {
            let mut have = have.borrow_mut();
            for a in attrs {
                if !have.iter().any(|h| h.name == a.name) {
                    have.push(a);
                }
            }
        }
    }

    fn remove_from_parent(&self, target: &Handle) {
        Self::detach(target);
    }

    fn reparent_children(&self, node: &Handle, new_parent: &Handle) {
        let moved: Vec<Handle> = node.children.borrow_mut().drain(..).collect();
        for c in moved {
            *c.parent.borrow_mut() = Rc::downgrade(new_parent);
            new_parent.children.borrow_mut().push(c);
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
                tag("svg", &[], 1, None),
                tag("title", &[], 1, None),
                tag("meta", &[("http-equiv", "refresh")], 1, None),
            ]
        );
        assert_eq!(
            tags("<svg><style>a&amp;b</style></svg>"),
            [tag("svg", &[], 1, None), tag("style", &[], 1, Some("a&b"))]
        );
        assert_eq!(
            tags("<svg><a xlink:href=x onclick=y /><foreignObject><p>x</p></foreignObject></svg>"),
            [
                tag("svg", &[], 1, None),
                tag("a", &[("xlink:href", "x"), ("onclick", "y")], 1, None),
                tag("foreignObject", &[], 1, None),
                tag("p", &[], 1, None),
            ]
        );
        assert_eq!(
            tags("<math><title><img src=x></title></math>"),
            [
                tag("math", &[], 1, None),
                tag("title", &[], 1, None),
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
}
