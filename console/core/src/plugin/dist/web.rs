//! What vetting reads of a page or a style sheet of a plugin's `dist/`
//! (plugin spec 2.0.0, part 3): each address it loads, so none is outside,
//! and no script written into the page, which no rule of part 3 could read.

/// One address a page or a style sheet names, and its line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ref {
    pub url: String,
    pub line: usize,
    /// A script's `src`: code, so a `data:` address is no file of `dist/`.
    pub script: bool,
}

/// What a file names, and the rules it breaks, each with its line.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Read {
    pub refs: Vec<Ref>,
    pub refusals: Vec<String>,
}

/// The attributes that load an address.
const LOADS: [&str; 2] = ["src", "href"];

/// A page: the `src` and `href` of each tag, the sheets of its `style`
/// tags, and any script written into it.
pub fn html(text: &str) -> Read {
    let mut r = Read::default();
    let lower = text.to_ascii_lowercase();
    let mut i = 0;
    while let Some(off) = text[i..].find('<') {
        i += off;
        if lower[i..].starts_with("<!--") {
            i = lower[i..].find("-->").map_or(text.len(), |e| i + e + 3);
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
        let (attrs, end) = attributes(text, i + 1 + name_len);
        let script = tag == "script";
        for (name, value, at) in attrs {
            if LOADS.contains(&name.as_str()) {
                r.refs.push(Ref {
                    url: value,
                    line: line_at(text, at),
                    script,
                });
            }
        }
        i = end;
        if script || tag == "style" {
            let close = format!("</{tag}");
            let stop = lower[i..].find(&close).map_or(text.len(), |e| i + e);
            let body = &text[i..stop];
            if script && !body.trim().is_empty() {
                r.refusals.push(format!(
                    "line {}: a script written into the page",
                    line_at(text, i)
                ));
            } else if !script {
                let base = line_at(text, i) - 1;
                let sheet = css(body);
                r.refs.extend(sheet.refs.into_iter().map(|mut s| {
                    s.line += base;
                    s
                }));
                r.refusals.extend(sheet.refusals);
            }
            i = stop;
        }
    }
    r
}

/// A tag's attributes from `i`, each lower-cased name with its value and
/// where the value starts, and where the tag ends.
fn attributes(text: &str, mut i: usize) -> (Vec<(String, String, usize)>, usize) {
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
        out.push((name, value.trim().to_string(), at));
        i = next;
    }
}

/// A style sheet: what each `@import` and `url()` loads.
pub fn css(text: &str) -> Read {
    let mut r = Read::default();
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'/' if b.get(i + 1) == Some(&b'*') => {
                let stop = text[i + 2..].find("*/").map_or(b.len(), |e| i + 2 + e + 2);
                let body = text[i + 2..stop.min(b.len())].trim_start();
                if (body.starts_with('#') || body.starts_with('@'))
                    && body[1..].trim_start().starts_with("sourceMappingURL=")
                {
                    r.refusals
                        .push(format!("line {}: a source map", line_at(text, i)));
                }
                i = stop;
            }
            q @ (b'"' | b'\'') => {
                let stop = text[i + 1..].find(q as char).map_or(b.len(), |e| i + 1 + e);
                if text[..i].trim_end().ends_with("@import") {
                    r.refs.push(Ref {
                        url: text[i + 1..stop].to_string(),
                        line: line_at(text, i),
                        script: false,
                    });
                }
                i = stop + 1;
            }
            _ if b[i..].len() >= 4 && b[i..i + 4].eq_ignore_ascii_case(b"url(") => {
                let from = i + 4;
                let stop = text[from..].find(')').map_or(b.len(), |e| from + e);
                let url = text[from..stop].trim().trim_matches(['"', '\'']);
                r.refs.push(Ref {
                    url: url.to_string(),
                    line: line_at(text, i),
                    script: false,
                });
                i = stop + 1;
            }
            _ => i += 1,
        }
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
            .map(|r| (r.url.as_str(), r.line, r.script))
            .collect()
    }

    #[test]
    fn a_page_names_its_scripts_sheets_and_links() {
        let r = html(
            "<!doctype html>\n\
             <html><head>\n\
             <link rel=\"stylesheet\" href=\"theme.css\">\n\
             <script type=\"module\" src='host.js'></script>\n\
             <!-- <script src=\"https://x.example/c.js\"></script> -->\n\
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
        let r = html("<p>x</p>\n<script>\n  alert(1)\n</script>\n");
        assert_eq!(r.refusals, ["line 2: a script written into the page"]);
        let r = html("<script type=\"importmap\">{\"imports\": {}}</SCRIPT>");
        assert_eq!(r.refusals, ["line 1: a script written into the page"]);
        let r = html("<script src=\"a.js\">  \n</script>");
        assert!(r.refusals.is_empty(), "{:?}", r.refusals);
        let r = html("<script>never closed");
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
             <iframe srcdoc=\"<script src='https://x.example/d.js'></script>\"></iframe>\n\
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
        let r = html("<iframe srcdoc='<script>go()</script>'></iframe>");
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
        let r = html("<script></scripty>go()</script>");
        assert_eq!(r.refusals, ["line 1: a script written into the page"]);
        let r = html("<svg><style><img src=x onerror=go()></style></svg>");
        assert_eq!(r.refusals, ["line 1: markup in a style tag"]);
        let r = html("<style>a > b { color: red }</style\n><script src=a.js></script >");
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
}
