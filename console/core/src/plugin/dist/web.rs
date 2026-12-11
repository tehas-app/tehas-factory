//! What vetting reads of a page or a style sheet of a plugin's `dist/`
//! (plugin spec 2.0.0, part 3): each address it loads, so none is outside,
//! and no script written into the page, which no rule of part 3 could read.
//! A page is read as a browser builds it (`plugin::page`, html5ever's
//! tokenizer and tree builder), and a sheet as a browser tokenizes it
//! (cssparser, the tokenizer of CSS Syntax Level 3); what a browser reads
//! only by recovering from an error of the tokenizer, a comment, markup in
//! raw text, a `<base>`, a classic script and SVG animation are refused,
//! not guessed at. A vetting aid: the gate's content security policy, the
//! frame's sandbox and the run's grants are the boundary.

use crate::plugin::page::{self, Part};
use cssparser::{ParseError, Parser, Token};

/// One address a page or a style sheet names, and its line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ref {
    pub url: String,
    pub line: usize,
    /// Code, a document or a sheet, not an image or a medium: a `data:`
    /// address there is no file of `dist/`.
    pub code: bool,
}

/// What a file names, and the rules it breaks, each with its line.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Read {
    pub refs: Vec<Ref>,
    pub refusals: Vec<String>,
}

/// The attributes that load one address.
const LOADS: [&str; 9] = [
    "src",
    "href",
    "xlink:href",
    "data",
    "action",
    "formaction",
    "poster",
    "background",
    "manifest",
];

/// The attributes that load a list of candidates, each an address and its
/// size.
const SETS: [&str; 2] = ["srcset", "imagesrcset"];

/// The tags whose `src`, `srcset`, `poster` or `href` is an image or a
/// medium, which a `data:` address may give.
const MEDIA: [&str; 8] = [
    "img", "picture", "source", "video", "audio", "track", "input", "image",
];

/// How deep a page in a `srcdoc` is read inside another: one further is
/// refused, not read, so no text is read more than five times.
const SRCDOC_DEPTH: usize = 4;

/// A page: the addresses each tag loads, the sheets of its `style` tags and
/// attributes, a page in `srcdoc`, and any script written into it.
#[cfg(test)]
pub fn html(text: &str) -> Read {
    html_within(text, &page::Budget::default())
}

/// A page as [`html`] reads it, building no more than `budget` has left,
/// the pages in its `srcdoc`s with it.
pub fn html_within(text: &str, budget: &page::Budget) -> Read {
    html_at(text, budget, 0)
}

/// A page `depth` levels of `srcdoc` down.
fn html_at(text: &str, budget: &page::Budget, depth: usize) -> Read {
    let mut r = Read::default();
    for part in page::parts_within(text, true, budget) {
        let (tag, attrs, foreign, line, body) = match part {
            Part::Comment { line } => {
                r.refusals.push(format!(
                    "line {line}: an HTML comment, which vetting does not read past"
                ));
                continue;
            }
            Part::Error { why, line } => {
                r.refusals.push(format!(
                    "line {line}: markup a browser reads only by recovering from an error ({})",
                    super::super::shown(&why, false)
                ));
                continue;
            }
            Part::Deep { line } => {
                r.refusals.push(format!(
                    "line {line}: elements nested deeper than 512, past what a browser builds"
                ));
                continue;
            }
            Part::More { errors } => {
                r.refusals.push(format!(
                    "and {errors} more errors of the tokenizer, counted and not listed"
                ));
                continue;
            }
            Part::Large { line } => {
                r.refusals.push(format!(
                    "line {line}: past {} elements, {} attributes or {} bytes of attributes built or compared, the most vetting builds of a plugin's pages",
                    page::MOST_ELEMENTS,
                    page::MOST_ATTRIBUTES,
                    page::MOST_ATTRIBUTE_BYTES
                ));
                continue;
            }
            Part::Wide { line } => {
                r.refusals.push(format!(
                    "line {line}: an element with more than {} attributes",
                    page::MOST_ON_ONE
                ));
                continue;
            }
            Part::Tag {
                name,
                attrs,
                foreign,
                line,
                body,
            } => (name, attrs, foreign, line, body),
        };
        match tag.as_str() {
            "base" => r.refusals.push(format!(
                "line {line}: a <base>, which would change what every other address names"
            )),
            "animate" | "set" => r.refusals.push(format!(
                "line {line}: an SVG <{tag}>, which can set an address no attribute holds"
            )),
            "plaintext" => r.refusals.push(format!(
                "line {line}: a <plaintext>, whose text runs to the end of the page"
            )),
            _ => tag_attributes(&mut r, &tag, &attrs, foreign, line, (budget, depth)),
        }
        let Some(body) = body else { continue };
        match tag.as_str() {
            "script" => {
                if !attrs
                    .iter()
                    .any(|(n, v)| n == "type" && v.eq_ignore_ascii_case("module"))
                {
                    r.refusals.push(format!(
                        "line {line}: a classic script, where every script is a module"
                    ));
                }
                if !body.trim().is_empty() {
                    r.refusals
                        .push(format!("line {line}: a script written into the page"));
                }
            }
            "style" if body.contains('<') => r
                .refusals
                .push(format!("line {line}: markup in a style tag")),
            "style" => merge(&mut r, css(&body), line),
            _ if body.contains('<') => r.refusals.push(format!(
                "line {line}: a < in a <{tag}>, whose text a browser does not read as markup"
            )),
            _ => {}
        }
    }
    r
}

/// What the attributes of one tag load, and the script they hold. An SVG
/// or MathML element's other attributes are read as CSS where they hold a
/// `(`: `fill`, `stroke`, `mask`, `clip-path`, `filter`, `cursor` and the
/// markers take a `url()`.
fn tag_attributes(
    r: &mut Read,
    tag: &str,
    attrs: &[(String, String)],
    foreign: bool,
    line: usize,
    (budget, depth): (&page::Budget, usize),
) {
    let media = MEDIA.contains(&tag);
    let refresh = tag == "meta"
        && attrs
            .iter()
            .any(|(n, v)| n == "http-equiv" && v.trim().eq_ignore_ascii_case("refresh"));
    for (name, value) in attrs {
        if name.starts_with("on") {
            r.refusals.push(format!(
                "line {line}: a script written into the page: {}",
                super::super::shown(name, super::super::is_key(name))
            ));
            continue;
        }
        if name == "attributionsrc" {
            r.refusals.push(format!(
                "line {line}: attributionsrc, which a browser fetches"
            ));
            continue;
        }
        let reads = LOADS.contains(&name.as_str())
            || SETS.contains(&name.as_str())
            || ["ping", "style", "srcdoc"].contains(&name.as_str())
            || (refresh && name == "content");
        if !reads {
            if foreign && value.contains('(') {
                merge(r, css(value), line);
            }
            continue;
        }
        let image =
            media && ["src", "srcset", "poster", "href", "xlink:href"].contains(&name.as_str());
        let urls: Vec<&str> = match name.as_str() {
            "style" => {
                merge(r, css(value), line);
                continue;
            }
            "srcdoc" if depth == SRCDOC_DEPTH => {
                r.refusals.push(format!(
                    "line {line}: a srcdoc nested deeper than {SRCDOC_DEPTH}, which vetting does not read"
                ));
                continue;
            }
            "srcdoc" => {
                merge(r, html_at(value, budget, depth + 1), line);
                continue;
            }
            "ping" => value.split_ascii_whitespace().collect(),
            "content" => refresh_url(value).into_iter().collect(),
            n if SETS.contains(&n) => value
                .split(',')
                .filter_map(|c| c.split_ascii_whitespace().next())
                .collect(),
            _ => vec![value.trim_ascii()],
        };
        r.refs.extend(urls.into_iter().map(|url| Ref {
            url: url.to_string(),
            line,
            code: !image,
        }));
    }
}

/// The address a refresh's `content` goes to: after the delay and a `;` or
/// `,`, past an optional `url=`, without its quotes. None: it reloads the
/// page.
fn refresh_url(content: &str) -> Option<&str> {
    let rest = content
        .trim_ascii_start()
        .trim_start_matches(|c: char| c.is_ascii_digit() || c == '.')
        .trim_ascii_start()
        .trim_start_matches([';', ','])
        .trim_ascii_start();
    let rest = match rest.get(..3) {
        Some(u) if u.eq_ignore_ascii_case("url") => {
            match rest[3..].trim_ascii_start().strip_prefix('=') {
                Some(after) => after.trim_ascii_start(),
                None => rest,
            }
        }
        _ => rest,
    };
    let url = rest.trim_matches(['"', '\'']).trim_ascii();
    (!url.is_empty()).then_some(url)
}

/// `part`'s addresses and refusals, read at `line` of the file, into `r`.
fn merge(r: &mut Read, part: Read, line: usize) {
    let base = line - 1;
    r.refs.extend(part.refs.into_iter().map(|mut s| {
        s.line += base;
        s
    }));
    r.refusals.extend(part.refusals.into_iter().map(|w| {
        match w
            .strip_prefix("line ")
            .and_then(|rest| rest.split_once(':'))
            .and_then(|(n, why)| Some((n.parse::<usize>().ok()?, why)))
        {
            Some((n, why)) => format!("line {}:{why}", n + base),
            None => w,
        }
    }));
}

/// The functions whose strings are addresses, as `url()`'s are.
const LOADING: [&str; 3] = ["image-set", "-webkit-image-set", "src"];

/// A style sheet: what each `@import`, `url()`, `image-set()` and `src()`
/// loads, read by the tokenizer browsers follow (cssparser), so escapes,
/// comments and the ends of strings are where a browser reads them. A
/// string or a `url()` a browser reads as bad (cut by a line's end) is
/// refused.
pub fn css(text: &str) -> Read {
    let mut r = Read::default();
    let mut p = Parser::new(text);
    tokens(&mut p, &mut r, None);
    r
}

/// The tokens of `p` to its end, into `r`. `loads`: the strings here are
/// addresses, code (a sheet) or not.
fn tokens(p: &mut Parser<'_>, r: &mut Read, loads: Option<bool>) {
    // After an `@import`, its string or `url()` is a sheet.
    let mut import = false;
    loop {
        let line = p.current_source_location().line as usize + 1;
        let Ok(token) = p.next_including_whitespace_and_comments() else {
            break;
        };
        let add = |r: &mut Read, url: &str, code: bool| {
            r.refs.push(Ref {
                url: url.to_string(),
                line,
                code,
            });
        };
        let nested: Option<Option<bool>> = match token {
            Token::WhiteSpace(_) => continue,
            Token::Comment(c) => {
                let body = c.trim_start();
                if (body.starts_with('#') || body.starts_with('@'))
                    && body[1..].trim_start().starts_with("sourceMappingURL=")
                {
                    r.refusals.push(format!("line {line}: a source map"));
                }
                continue;
            }
            Token::AtKeyword(k) => {
                import = k.eq_ignore_ascii_case("import");
                continue;
            }
            Token::QuotedString(s) => {
                if import {
                    add(r, s, true);
                } else if let Some(code) = loads {
                    add(r, s, code);
                }
                None
            }
            Token::UnquotedUrl(u) => {
                add(r, u, import);
                None
            }
            Token::BadUrl(_) | Token::BadString(_) => {
                r.refusals.push(format!(
                    "line {line}: a string or a url() a line's end cuts, which a browser reads as bad"
                ));
                None
            }
            Token::Function(name) => {
                let name = name.to_ascii_lowercase();
                Some(if name == "url" {
                    Some(import)
                } else if LOADING.contains(&name.as_str()) {
                    Some(false)
                } else {
                    None
                })
            }
            Token::ParenthesisBlock | Token::SquareBracketBlock | Token::CurlyBracketBlock => {
                Some(None)
            }
            _ => None,
        };
        if let Some(inner) = nested {
            let _ = p.parse_nested_block(|p| {
                tokens(p, r, inner);
                Ok::<(), ParseError<()>>(())
            });
        }
        import = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn urls(r: &Read) -> Vec<(&str, usize, bool)> {
        r.refs
            .iter()
            .map(|r| (r.url.as_str(), r.line, r.code))
            .collect()
    }

    #[test]
    fn a_page_names_its_scripts_sheets_and_links() {
        let r = html(
            "<!doctype html>\n\
             <html><head>\n\
             <link rel=\"stylesheet\" href=\"theme.css\">\n\
             <script type=\"module\" src='host.js'></script>\n\
             <p>a page</p>\n\
             </head><body><img src=icon.svg alt=\"a > b\"><a HREF=\"#top\">top</a>\n\
             <style>.a { background: url(\"bg.css\"); }</style>\n\
             </body></html>\n",
        );
        assert_eq!(
            urls(&r),
            [
                ("theme.css", 3, true),
                ("host.js", 4, true),
                ("icon.svg", 6, false),
                ("#top", 6, true),
                ("bg.css", 7, false),
            ]
        );
        assert!(r.refusals.is_empty(), "{:?}", r.refusals);
    }

    #[test]
    fn a_script_written_into_the_page_is_refused() {
        let r = html("<p>x</p>\n<script type=module>\n  alert(1)\n</script>\n");
        assert_eq!(r.refusals, ["line 2: a script written into the page"]);
        let r = html("<script type=\"importmap\">{\"imports\": {}}</SCRIPT>");
        assert_eq!(
            r.refusals,
            [
                "line 1: a classic script, where every script is a module",
                "line 1: a script written into the page"
            ]
        );
        let r = html("<script type=module src=\"a.js\">  \n</script>");
        assert!(r.refusals.is_empty(), "{:?}", r.refusals);
        let r = html("<script type=module>never closed");
        assert_eq!(r.refusals, ["line 1: a script written into the page"]);
    }

    #[test]
    fn a_sheet_names_its_imports_and_urls_and_no_source_map() {
        let r = css("@import \"base.css\";\n\
             @import url(more.css);\n\
             /* url(\"comment.png\") */\n\
             .a { background: url( 'a.png' ) }\n\
             .b { content: \"url(not-a-load)\"; }\n");
        assert_eq!(
            urls(&r),
            [
                ("base.css", 1, true),
                ("more.css", 2, true),
                ("a.png", 4, false)
            ]
        );
        assert!(r.refusals.is_empty(), "{:?}", r.refusals);
        let r = css(".a{}\n/*# sourceMappingURL=a.css.map */\n");
        assert_eq!(r.refusals, ["line 2: a source map"]);
    }

    /// An event handler is script written into the page, as a `<script>`
    /// body is. A second `<body>` tag's attributes join the body a browser
    /// has already built, at the line it was built at.
    #[test]
    fn an_event_handler_is_a_script_written_into_the_page() {
        let r = html("<img src=a.png onerror=\"alert(1)\">\n<body ONLOAD=go()>\n<p on=1>");
        assert_eq!(
            r.refusals,
            [
                "line 1: a script written into the page: onload",
                "line 1: a script written into the page: onerror",
                "line 3: a script written into the page: on",
            ]
        );
    }

    /// Each attribute that loads an address is read, not only `src` and
    /// `href`.
    #[test]
    fn every_attribute_that_loads_is_read() {
        let r = html(
            "<img srcset=\"a.png 1x, https://x.example/b.png 2x\">\n\
             <object data=\"https://x.example/o\"></object>\n\
             <form action=\"https://x.example/f\"><button formaction=\"//x.example/g\">g</button></form>\n\
             <video poster=\"p.png\"></video>\n\
             <meta http-equiv=\"Refresh\" content=\"0; URL='https://x.example/r'\">\n\
             <svg><image xlink:href=\"https://x.example/i.svg\"/></svg>\n\
             <a ping=\"https://x.example/p a.png\" href=\"#\">p</a>\n\
             <div style=\"background: url(https://x.example/s.png)\"></div>\n\
             <link rel=preload as=image imagesrcset=\"https://x.example/l.png 1x\">\n\
             <iframe srcdoc=\"<script type=module src='https://x.example/d.js'></script>\"></iframe>\n\
             <meta http-equiv=refresh content=\"5;https://x.example/t\">\n\
             <meta http-equiv=refresh content=\"5\">\n",
        );
        assert_eq!(
            urls(&r),
            [
                ("a.png", 1, false),
                ("https://x.example/b.png", 1, false),
                ("https://x.example/o", 2, true),
                ("https://x.example/f", 3, true),
                ("//x.example/g", 3, true),
                ("p.png", 4, false),
                ("https://x.example/r", 5, true),
                ("https://x.example/i.svg", 6, false),
                ("https://x.example/p", 7, true),
                ("a.png", 7, true),
                ("#", 7, true),
                ("https://x.example/s.png", 8, false),
                ("https://x.example/l.png", 9, true),
                ("https://x.example/d.js", 10, true),
                ("https://x.example/t", 11, true),
            ]
        );
        assert!(r.refusals.is_empty(), "{:?}", r.refusals);
    }

    /// A page in `srcdoc` is held to the rules of a page.
    #[test]
    fn a_page_in_srcdoc_keeps_the_rules_of_a_page() {
        let r = html("<iframe srcdoc=\"<p onclick=go()>x</p>\"></iframe>");
        assert_eq!(
            r.refusals,
            ["line 1: a script written into the page: onclick"]
        );
        let r = html("<iframe srcdoc='<script type=module>go()</script>'></iframe>");
        assert_eq!(r.refusals, ["line 1: a script written into the page"]);
    }

    /// A character reference is decoded as a browser decodes it, in an
    /// address, a page in `srcdoc` and a style; a `<base>` would change
    /// what every other address names and is refused.
    #[test]
    fn a_character_reference_is_decoded_and_a_base_is_refused() {
        let r = html(
            "<script type=module src=\"https&colon;//evil.example/x.js\"></script>\n\
             <iframe srcdoc=\"&lt;script type=module&gt;go()&lt;/script&gt;\"></iframe>\n\
             <div style=\"background: url(https&#58;//evil.example/a.png)\"></div>\n\
             <base href=\"./\">\n",
        );
        assert_eq!(
            urls(&r),
            [
                ("https://evil.example/x.js", 1, true),
                ("https://evil.example/a.png", 3, false),
            ]
        );
        assert_eq!(
            r.refusals,
            [
                "line 2: a script written into the page",
                "line 4: a <base>, which would change what every other address names",
            ]
        );
    }

    /// A tag that only starts with `</script` does not end a script; a
    /// style tag holds no markup, and inside an `<svg>` its markup is read
    /// as the tags a browser builds, its references decoded.
    #[test]
    fn a_script_or_a_style_ends_only_at_its_own_closing_tag() {
        let r = html("<script type=module></scripty>go()</script>");
        assert_eq!(r.refusals, ["line 1: a script written into the page"]);
        let r = html("<style><img src=x onerror=go()></style>");
        assert_eq!(r.refusals, ["line 1: markup in a style tag"]);
        let r = html("<svg><style><img src=x onerror=go()></style></svg>");
        assert_eq!(
            r.refusals,
            ["line 1: a script written into the page: onerror"]
        );
        let r = html("<svg><style>.a{background:url(https&colon;//x.example/a.png)}</style></svg>");
        assert_eq!(urls(&r), [("https://x.example/a.png", 1, false)]);
        let r =
            html("<style>a > b { color: red }</style\n><script type=module src=a.js></script >");
        assert!(r.refusals.is_empty(), "{:?}", r.refusals);
    }

    /// A sheet's escapes are read as the browser reads them, an `@import`
    /// in any case and past a comment, and the strings of `image-set()`
    /// and `src()` as addresses.
    #[test]
    fn a_sheet_is_read_through_its_escapes_and_comments() {
        let r = css("@IMPORT \"https://x.example/a.css\";\n\
             @import/**/'https://x.example/b.css';\n\
             .a { background: \\75 rl(https://x.example/c.png) }\n\
             .b { background: url(https\\:\\/\\/x.example/d.png) }\n\
             .c { background: image-set(\"https://x.example/e.png\" 1x, url(f.png) 2x) }\n\
             @font-face { src: src(\"https://x.example/g.woff\") }\n\
             .md\\:flex, .\\32xl { content: \"\\201C\" }\n\
             .d { background: url\\(not-a-load.png) }\n");
        assert_eq!(
            urls(&r),
            [
                ("https://x.example/a.css", 1, true),
                ("https://x.example/b.css", 2, true),
                ("https://x.example/c.png", 3, false),
                ("https://x.example/d.png", 4, false),
                ("https://x.example/e.png", 5, false),
                ("f.png", 5, false),
                ("https://x.example/g.woff", 6, false),
            ]
        );
        assert!(r.refusals.is_empty(), "{:?}", r.refusals);
    }

    /// A sheet is read by the tokenizer browsers follow: no escape inside a
    /// comment, a string ended by a CR, a form feed or a line feed is bad
    /// and refused, and what follows it is read as rules.
    #[test]
    fn a_sheet_is_tokenized_as_a_browser_tokenizes_it() {
        let r = css("/* \\*/ @import url(https://x.example/a.css); /* */\n");
        assert_eq!(urls(&r), [("https://x.example/a.css", 1, true)]);
        for cut in ['\n', '\r', '\u{c}'] {
            let r = css(&format!(
                "a{{content:\"x{cut}}} b{{background:url(https://x.example/b.png)}} /*\"}}\n"
            ));
            assert_eq!(urls(&r), [("https://x.example/b.png", 2, false)], "{cut:?}");
            assert_eq!(
                r.refusals,
                ["line 1: a string or a url() a line's end cuts, which a browser reads as bad"],
                "{cut:?}"
            );
        }
    }

    /// Text that is not ASCII is read past, not cut inside a character.
    #[test]
    fn text_beyond_ascii_is_read_whole() {
        let r = css(".a::before { content: \"\u{e4}\u{2192}\"; } \u{e4}\u{e4} .b { background: URL(\u{e4}.png) }");
        assert_eq!(r.refs.len(), 1);
        assert_eq!(r.refs[0].url, "\u{e4}.png");
        let r = html("<p title=\u{e4}\u{e4}>\u{2192}</p><img src=\"\u{e4}.png\" alt=\u{e4}>");
        assert_eq!(r.refs.len(), 1);
        assert_eq!(r.refs[0].url, "\u{e4}.png");
    }

    /// A browser ends a comment at `--!>`, and reads `<!--` as text in a
    /// raw text element: a page holding a comment, or a `<` in such an
    /// element, is refused rather than read as the browser would.
    #[test]
    fn a_comment_and_markup_in_raw_text_are_refused() {
        for page in [
            "<!-- x --!> <script type=module src=\"https://evil.example/x.js\"></script> <!-- -->",
            "<textarea><!--</textarea><script type=module src=\"https://evil.example/x.js\"></script><!-- --></textarea>",
            "<title><!--</title><img src=x onerror=\"go()\"><!-- --></title>",
            "<noscript><!--</noscript><script src=\"https://evil.example/x.js\"></script>--></noscript>",
            "<p>a</p><!-- a note -->",
            "<textarea>a < b</textarea>",
            "<title>a<b</title>",
            "<xmp><p></xmp>",
            "<noembed><p></noembed>",
            "<noframes><p></noframes>",
            "<iframe><p></iframe>",
        ] {
            assert!(!html(page).refusals.is_empty(), "{page}");
        }
        let r = html("<title>plain</title><textarea>a &gt; b</textarea>");
        assert!(r.refusals.is_empty(), "{:?}", r.refusals);
    }

    /// `&#82;efresh` is a refresh to a browser and so to vetting; a
    /// reference in a tag's name is not decoded by either.
    #[test]
    fn a_character_reference_in_an_attribute_is_read_decoded() {
        let r = html("<meta http-equiv=\"&#82;efresh\" content=\"0;url=https://evil.example/\">");
        assert_eq!(urls(&r), [("https://evil.example/", 1, true)]);
        let r = html("<scr&#105;pt type=module>go()</scr&#105;pt>");
        assert!(r.refusals.is_empty() && r.refs.is_empty(), "{r:?}");
    }

    /// What a browser reads only by recovering from an error is refused:
    /// a `<` that starts no tag, a reference with no `;`, a doubled
    /// attribute, a `<plaintext>`.
    #[test]
    fn a_page_the_tokenizer_reads_with_an_error_is_refused() {
        for page in [
            "<p>a < b</p>",
            "<p title=\"a &amp b\">x</p>",
            "<p id=a id=b>x</p>",
            "<plaintext><p>",
        ] {
            assert!(!html(page).refusals.is_empty(), "{page}");
        }
    }

    /// Every script is a module: a classic script, by `src` or with
    /// another type, is refused.
    #[test]
    fn a_classic_script_is_refused() {
        for page in [
            "<script src=\"a.js\"></script>",
            "<script type=\"text/javascript\" src=\"a.js\"></script>",
            "<svg><script href=\"a.js\"></script></svg>",
        ] {
            assert!(!html(page).refusals.is_empty(), "{page}");
        }
        let r = html("<script type=\"Module\" src=\"a.js\"></script>");
        assert!(r.refusals.is_empty(), "{:?}", r.refusals);
    }

    /// SVG `<animate>` and `<set>` can set an address no attribute holds,
    /// and `attributionsrc` fetches one: all three are refused.
    #[test]
    fn svg_animation_and_attributionsrc_are_refused() {
        for page in [
            "<svg><a href=\"#\"><animate attributeName=\"href\" to=\"javascript:go()\"/>x</a></svg>",
            "<svg><image href=\"a.png\"><set attributeName=\"xlink:href\" to=\"https://evil.example/x.png\"/></image></svg>",
            "<svg><a><ANIMATE attributeName=href values=\"https://evil.example/\"/></a></svg>",
            "<img src=\"a.png\" attributionsrc=\"https://evil.example/r\">",
            "<a href=\"#\" attributionsrc>x</a>",
        ] {
            assert!(!html(page).refusals.is_empty(), "{page}");
        }
    }

    /// A page in a `srcdoc` nested in another is read to four levels; a
    /// fifth is refused, not read, so no page is read more than five times.
    #[test]
    fn a_srcdoc_nested_deeper_than_4_is_refused() {
        let nest = |n: usize| {
            let mut page = "<p onclick=go()>x</p>".to_string();
            for _ in 0..n {
                page = format!(
                    "<iframe srcdoc=\"{}\"></iframe>",
                    page.replace('&', "&amp;").replace('"', "&quot;")
                );
            }
            html(&page).refusals
        };
        assert_eq!(nest(4), ["line 1: a script written into the page: onclick"]);
        assert_eq!(
            nest(5),
            ["line 1: a srcdoc nested deeper than 4, which vetting does not read"]
        );
    }
}
