//! What vetting reads of a page or a style sheet of a plugin's `dist/`
//! (plugin spec 2.0.0, part 3): each address it loads, so none is outside,
//! and no script written into the page, which no rule of part 3 could read.
//! A vetting aid, not the fence: what it cannot read as a browser would (a
//! character reference, a comment, markup in a raw text element, a
//! `<base>`, a classic script, SVG animation) is refused, not guessed at.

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

/// The elements whose text a browser reads as text, not markup, to their
/// closing tag: a `<` in one is refused, as a `<!--` there is no comment.
const RAW: [&str; 7] = [
    "textarea", "title", "noscript", "xmp", "noembed", "noframes", "iframe",
];

/// The tags whose `src`, `srcset`, `poster` or `href` is an image or a
/// medium, which a `data:` address may give.
const MEDIA: [&str; 8] = [
    "img", "picture", "source", "video", "audio", "track", "input", "image",
];

/// A page: the addresses each tag loads, the sheets of its `style` tags and
/// attributes, a page in `srcdoc`, and any script written into it.
pub fn html(text: &str) -> Read {
    let mut r = Read::default();
    let lower = text.to_ascii_lowercase();
    let mut i = 0;
    while let Some(off) = text[i..].find('<') {
        i += off;
        if lower[i..].starts_with("<!--") {
            r.refusals.push(format!(
                "line {}: an HTML comment, which vetting does not read past",
                line_at(text, i)
            ));
            i += 4;
            continue;
        }
        let name_len = text[i + 1..]
            .find(|c: char| !c.is_ascii_alphanumeric())
            .unwrap_or(text.len() - i - 1);
        if name_len == 0 {
            i += 1;
            continue;
        }
        let tag = lower[i + 1..i + 1 + name_len].to_string();
        let tag_line = line_at(text, i);
        if text[i + 1 + name_len..].starts_with('&') {
            r.refusals.push(format!(
                "line {tag_line}: a character reference (&) in a tag's name"
            ));
        }
        let (attrs, end) = attributes(text, i + 1 + name_len);
        if tag == "base" {
            r.refusals.push(format!(
                "line {tag_line}: a <base>, which would change what every other address names"
            ));
        } else if tag == "animate" || tag == "set" {
            r.refusals.push(format!(
                "line {tag_line}: an SVG <{tag}>, which can set an address no attribute holds"
            ));
        } else {
            tag_attributes(&mut r, text, &tag, &attrs);
        }
        i = end;
        let script = tag == "script";
        if script
            && !attrs.iter().any(|(n, v, _)| {
                n == "type"
                    && v.as_deref()
                        .is_some_and(|v| v.eq_ignore_ascii_case("module"))
            })
        {
            r.refusals.push(format!(
                "line {tag_line}: a classic script, where every script is a module"
            ));
        }
        if RAW.contains(&tag.as_str()) {
            let stop = closing(&lower, i, &tag);
            if text[i..stop].contains('<') {
                r.refusals.push(format!(
                    "line {}: a < in a <{tag}>, whose text a browser does not read as markup",
                    line_at(text, i)
                ));
            }
            i = stop;
            continue;
        }
        if script || tag == "style" {
            let stop = closing(&lower, i, &tag);
            let body = &text[i..stop];
            if script && !body.trim().is_empty() {
                r.refusals.push(format!(
                    "line {}: a script written into the page",
                    line_at(text, i)
                ));
            } else if !script && body.contains('<') {
                r.refusals
                    .push(format!("line {}: markup in a style tag", line_at(text, i)));
            } else if !script {
                merge(&mut r, css(body), line_at(text, i));
            }
            i = stop;
        }
    }
    r
}

/// What the attributes of one tag load, and the script they hold.
fn tag_attributes(r: &mut Read, text: &str, tag: &str, attrs: &[Attr]) {
    let media = MEDIA.contains(&tag);
    let refresh = tag == "meta"
        && attrs.iter().any(|(n, v, _)| {
            n == "http-equiv"
                && v.as_deref()
                    .is_some_and(|v| v.eq_ignore_ascii_case("refresh"))
        });
    for (name, value, at) in attrs {
        let line = line_at(text, *at);
        if name.contains('&') {
            r.refusals.push(format!(
                "line {line}: a character reference (&) in an attribute's name"
            ));
            continue;
        }
        if name.starts_with("on") {
            r.refusals.push(format!(
                "line {line}: a script written into the page: {name}"
            ));
            continue;
        }
        if name == "attributionsrc" {
            r.refusals.push(format!(
                "line {line}: attributionsrc, which a browser fetches"
            ));
            continue;
        }
        let Some(value) = value else { continue };
        if value.contains('&') {
            r.refusals.push(format!(
                "line {line}: {name} holds a character reference (&), which vetting does not decode"
            ));
            continue;
        }
        let reads = LOADS.contains(&name.as_str())
            || SETS.contains(&name.as_str())
            || ["ping", "style", "srcdoc"].contains(&name.as_str())
            || (refresh && name == "content");
        if !reads {
            continue;
        }
        let image =
            media && ["src", "srcset", "poster", "href", "xlink:href"].contains(&name.as_str());
        let urls: Vec<&str> = match name.as_str() {
            "style" => {
                merge(r, css(value), line);
                continue;
            }
            "srcdoc" => {
                merge(r, html(value), line);
                continue;
            }
            "ping" => value.split_ascii_whitespace().collect(),
            "content" => refresh_url(value).into_iter().collect(),
            n if SETS.contains(&n) => value
                .split(',')
                .filter_map(|c| c.split_ascii_whitespace().next())
                .collect(),
            _ => vec![value.as_str()],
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
        .trim_start()
        .trim_start_matches(|c: char| c.is_ascii_digit() || c == '.')
        .trim_start()
        .trim_start_matches([';', ','])
        .trim_start();
    let rest = match rest.get(..3) {
        Some(u) if u.eq_ignore_ascii_case("url") => {
            match rest[3..].trim_start().strip_prefix('=') {
                Some(after) => after.trim_start(),
                None => rest,
            }
        }
        _ => rest,
    };
    let url = rest.trim_matches(['"', '\'']).trim();
    (!url.is_empty()).then_some(url)
}

/// Where the body of a `<tag>` opened before `i` ends: at `</tag` followed
/// by a space, a `/` or a `>`, as a browser ends it, or at the end.
fn closing(lower: &str, mut i: usize, tag: &str) -> usize {
    let close = format!("</{tag}");
    while let Some(e) = lower[i..].find(&close) {
        let at = i + e;
        match lower.as_bytes().get(at + close.len()) {
            None => return at,
            Some(b) if b.is_ascii_whitespace() || *b == b'/' || *b == b'>' => return at,
            Some(_) => i = at + close.len(),
        }
    }
    lower.len()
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

/// One attribute: its lower-cased name, its value (None: written with no
/// value), and where it starts.
type Attr = (String, Option<String>, usize);

/// A tag's attributes from `i`, each lower-cased name with its value and
/// where the value starts, and where the tag ends.
fn attributes(text: &str, mut i: usize) -> (Vec<Attr>, usize) {
    let b = text.as_bytes();
    let mut out = Vec::new();
    loop {
        while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b'/') {
            i += 1;
        }
        if i >= b.len() {
            return (out, i);
        }
        if b[i] == b'>' {
            return (out, i + 1);
        }
        let from = i;
        while i < b.len() && !b[i].is_ascii_whitespace() && !b"=>/".contains(&b[i]) {
            i += 1;
        }
        let name = text[from..i].to_ascii_lowercase();
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= b.len() || b[i] != b'=' {
            out.push((name, None, from));
            continue;
        }
        i += 1;
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let (value, at, next) = match b.get(i) {
            Some(q @ (b'"' | b'\'')) => {
                let stop = text[i + 1..]
                    .find(*q as char)
                    .map_or(b.len(), |e| i + 1 + e);
                (&text[i + 1..stop], i + 1, (stop + 1).min(b.len()))
            }
            _ => {
                let stop = text[i..]
                    .find(|c: char| c.is_ascii_whitespace() || c == '>')
                    .map_or(b.len(), |e| i + e);
                (&text[i..stop], i, stop)
            }
        };
        out.push((name, Some(value.trim().to_string()), at));
        i = next;
    }
}

/// One character of a sheet, its escapes decoded, with its line.
#[derive(Clone, Copy)]
struct Ch {
    ch: char,
    /// Written as an escape: never a quote, a bracket or a comment's mark.
    esc: bool,
    line: usize,
}

/// A sheet's characters, each escape decoded as a browser decodes it: a
/// backslash and up to six hex digits (and one space after them), or a
/// backslash and any other character but a line's end.
fn decode(text: &str) -> Vec<Ch> {
    let s: Vec<char> = text.chars().collect();
    let mut out = Vec::with_capacity(s.len());
    let mut line = 1;
    let mut i = 0;
    while i < s.len() {
        let here = line;
        if s[i] == '\\' && s.get(i + 1).is_some_and(|c| *c != '\n') {
            let hex: String = s[i + 1..]
                .iter()
                .take(6)
                .take_while(|c| c.is_ascii_hexdigit())
                .collect();
            let ch = if hex.is_empty() {
                i += 2;
                s[i - 1]
            } else {
                i += 1 + hex.len();
                if s.get(i).is_some_and(|c| c.is_whitespace()) {
                    if s[i] == '\n' {
                        line += 1;
                    }
                    i += 1;
                }
                u32::from_str_radix(&hex, 16)
                    .ok()
                    .and_then(char::from_u32)
                    .filter(|c| *c != '\0')
                    .unwrap_or('\u{fffd}')
            };
            out.push(Ch {
                ch,
                esc: true,
                line: here,
            });
            continue;
        }
        if s[i] == '\n' {
            line += 1;
        }
        out.push(Ch {
            ch: s[i],
            esc: false,
            line: here,
        });
        i += 1;
    }
    out
}

/// The functions whose strings are addresses, as `url()`'s are.
const LOADING: [&str; 3] = ["image-set", "-webkit-image-set", "src"];

/// A style sheet: what each `@import`, `url()`, `image-set()` and `src()`
/// loads, read through its escapes and comments.
pub fn css(text: &str) -> Read {
    let mut r = Read::default();
    let c = decode(text);
    let plain = |i: usize, ch: char| c.get(i).is_some_and(|x| x.ch == ch && !x.esc);
    let name_char = |i: usize| {
        c.get(i).is_some_and(|x| {
            x.esc || x.ch.is_alphanumeric() || x.ch == '-' || x.ch == '_' || !x.ch.is_ascii()
        })
    };
    let add = |r: &mut Read, url: String, line: usize, code: bool| {
        r.refs.push(Ref { url, line, code });
    };
    // After an `@import`, its string or `url()` is a sheet.
    let mut import = false;
    // The depth of brackets, and the depths of open functions whose strings
    // load.
    let mut depth = 0usize;
    let mut loading: Vec<usize> = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let line = c[i].line;
        if plain(i, '/') && plain(i + 1, '*') {
            let from = i + 2;
            i = from;
            while i < c.len() && !(plain(i, '*') && plain(i + 1, '/')) {
                i += 1;
            }
            let body: String = c[from..i.min(c.len())].iter().map(|x| x.ch).collect();
            let body = body.trim_start();
            if (body.starts_with('#') || body.starts_with('@'))
                && body[1..].trim_start().starts_with("sourceMappingURL=")
            {
                r.refusals.push(format!("line {line}: a source map"));
            }
            i += 2;
            continue;
        }
        if plain(i, '"') || plain(i, '\'') {
            let q = c[i].ch;
            let mut s = String::new();
            i += 1;
            while i < c.len() && !plain(i, q) && !plain(i, '\n') {
                if plain(i, '\\') {
                    i += 2;
                    continue;
                }
                s.push(c[i].ch);
                i += 1;
            }
            i += 1;
            if import || !loading.is_empty() {
                add(&mut r, s, line, import);
            }
            import = false;
            continue;
        }
        if plain(i, '@') {
            let from = i + 1;
            i = from;
            while name_char(i) {
                i += 1;
            }
            let word: String = c[from..i].iter().map(|x| x.ch).collect();
            import = word.eq_ignore_ascii_case("import");
            continue;
        }
        if name_char(i) {
            let from = i;
            while name_char(i) {
                i += 1;
            }
            if !plain(i, '(') {
                import = false;
                continue;
            }
            let word: String = c[from..i]
                .iter()
                .map(|x| x.ch.to_ascii_lowercase())
                .collect();
            i += 1;
            let mut open = i;
            while c.get(open).is_some_and(|x| x.ch.is_whitespace() && !x.esc) {
                open += 1;
            }
            if word == "url" && !(plain(open, '"') || plain(open, '\'')) {
                let mut stop = open;
                while stop < c.len() && !plain(stop, ')') {
                    stop += 1;
                }
                let url: String = c[open..stop].iter().map(|x| x.ch).collect();
                add(&mut r, url.trim().to_string(), line, import);
                import = false;
                i = stop + 1;
                continue;
            }
            depth += 1;
            if word == "url" || LOADING.contains(&word.as_str()) {
                loading.push(depth);
            }
            continue;
        }
        if plain(i, '(') {
            depth += 1;
        } else if plain(i, ')') {
            if loading.last() == Some(&depth) {
                loading.pop();
                import = false;
            }
            depth = depth.saturating_sub(1);
        } else if !c[i].ch.is_whitespace() {
            import = false;
        }
        i += 1;
    }
    r
}

/// The line of the byte at `i`.
fn line_at(text: &str, i: usize) -> usize {
    text.as_bytes()[..i.min(text.len())]
        .iter()
        .filter(|b| **b == b'\n')
        .count()
        + 1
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
    /// body is.
    #[test]
    fn an_event_handler_is_a_script_written_into_the_page() {
        let r = html("<img src=a.png onerror=\"alert(1)\">\n<body ONLOAD=go()>\n<p on=1>");
        assert_eq!(
            r.refusals,
            [
                "line 1: a script written into the page: onerror",
                "line 2: a script written into the page: onload",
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

    /// A character reference could spell any address, and a `<base>` would
    /// change what every other one names: both are refused, not decoded.
    #[test]
    fn a_character_reference_in_an_address_and_a_base_are_refused() {
        let r = html(
            "<script type=module src=\"https&colon;//evil.example/x.js\"></script>\n\
             <iframe srcdoc=\"&lt;script&gt;go()&lt;/script&gt;\"></iframe>\n\
             <div style=\"background: url(https&#58;//evil.example/a.png)\"></div>\n\
             <base href=\"./\">\n",
        );
        assert!(r.refs.is_empty(), "{:?}", r.refs);
        assert_eq!(
            r.refusals,
            [
                "line 1: src holds a character reference (&), which vetting does not decode",
                "line 2: srcdoc holds a character reference (&), which vetting does not decode",
                "line 3: style holds a character reference (&), which vetting does not decode",
                "line 4: a <base>, which would change what every other address names",
            ]
        );
    }

    /// A tag that only starts with `</script` does not end a script, and a
    /// style tag holds no markup, which inside an `<svg>` would be read as
    /// tags.
    #[test]
    fn a_script_or_a_style_ends_only_at_its_own_closing_tag() {
        let r = html("<script type=module></scripty>go()</script>");
        assert_eq!(r.refusals, ["line 1: a script written into the page"]);
        let r = html("<svg><style><img src=x onerror=go()></style></svg>");
        assert_eq!(r.refusals, ["line 1: markup in a style tag"]);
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
        let r = html("<title>plain</title><textarea>a &gt b</textarea>");
        assert!(r.refusals.is_empty(), "{:?}", r.refusals);
    }

    /// A character reference anywhere in an attribute's value, or in a tag's
    /// or an attribute's name, is refused: `&#82;efresh` is a refresh.
    #[test]
    fn a_character_reference_in_any_attribute_or_name_is_refused() {
        for page in [
            "<meta http-equiv=\"&#82;efresh\" content=\"0;url=https://evil.example/\">",
            "<p title=\"a &amp; b\">x</p>",
            "<p data-&#x61;=\"1\">x</p>",
            "<p &#x61;>x</p>",
            "<scr&#105;pt type=module src=a.js></scr&#105;pt>",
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
}
