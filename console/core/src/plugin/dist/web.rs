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
                ("theme.css", 3, false),
                ("host.js", 4, true),
                ("icon.svg", 6, false),
                ("#top", 6, false),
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
                ("base.css", 1, false),
                ("more.css", 2, false),
                ("a.png", 4, false)
            ]
        );
        assert!(r.refusals.is_empty(), "{:?}", r.refusals);
        let r = css(".a{}\n/*# sourceMappingURL=a.css.map */\n");
        assert_eq!(r.refusals, ["line 2: a source map"]);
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
