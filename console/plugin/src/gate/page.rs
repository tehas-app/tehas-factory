//! The gate's own pages: the sign-in, a refusal, the findings of a hook.
//! Every text in them is escaped, and each carries the policy of the
//! gate's own blocks ([`blocks`]), with no read of its bytes.

use super::csp::{self, Blocks};
use tehas_core::plugin::{
    adapter_label,
    verdict::{End, Word},
};

pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c if c.is_control() && c != '\n' => {}
            c => out.push(c),
        }
    }
    out
}

// A page in a view's opaque frame is `framed` ([`POLL`]): it shows its
// `frame` lines in place of its `top` ones.
const STYLE: &str = "body{font:16px/1.5 system-ui,sans-serif;max-width:40em;margin:2em auto;padding:0 16px}li{margin:.5em 0}code{font-size:.9em}.frame,.framed .top{display:none}.framed .frame{display:block}";

/// A page of `title` and `body`, which is HTML the gate made, with the
/// gate's poll of the sign-in when `poll`: no block but those [`blocks`]
/// names.
fn page(title: &str, body: &str, poll: bool) -> Vec<u8> {
    let script = if poll {
        format!("<script>{POLL}</script>")
    } else {
        String::new()
    };
    format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{}</title><style>{STYLE}</style></head><body><h1>{}</h1>{body}{script}</body></html>\n",
        escape(title),
        escape(title)
    )
    .into_bytes()
}

/// The inline blocks of the gate's own pages: its one style and its one
/// script, whichever a page holds. Every other text in them is escaped.
pub fn blocks() -> Blocks {
    Blocks {
        scripts: vec![csp::hash(POLL.as_bytes())],
        styles: vec![csp::hash(STYLE.as_bytes())],
    }
}

/// At the top level, polls `/_session` every 3 seconds and reloads once it
/// is signed in, as the page waits for the sign-in in another tab. In a
/// view's frame, whose origin is opaque, a poll could carry no cookie and
/// the sandbox lets no link open the sign-in: the page is marked `framed`,
/// which shows the prompt to open the view in a tab of its own, and asks
/// nothing of the network.
const POLL: &str = "if(self.origin==='null'){document.documentElement.className='framed'}else{setInterval(function(){fetch('/_session',{credentials:'same-origin'}).then(function(r){if(r.ok)location.reload()})},3000)}";

/// The sign-in page of a plugin's name: at the top level, a link that opens
/// the sign-in in a tab of its own, `start`; in a view's frame, a prompt to
/// open the view in a tab of its own and sign in there.
pub fn sign_in(label: &str, start: &str) -> Vec<u8> {
    // The provider is named by the label of the release's default entry,
    // escaped as any value.
    let who = escape(adapter_label());
    let body = format!(
        "<p>Sign in with {who} to see {}.</p><p class=\"top\"><a href=\"{}\" target=\"_blank\" rel=\"noopener\">Sign in with {who}</a></p><p class=\"top\">The sign-in opens in a new tab. This page reloads when it is done.</p><p class=\"frame\">The sign-in does not open inside the dashboard. Open this view in a new tab, sign in there, then open it here again.</p>",
        escape(label),
        escape(start)
    );
    page("Sign in", &body, true)
}

pub fn refusal(title: &str, why: &str) -> Vec<u8> {
    page(title, &format!("<p>{}</p>", escape(why)), false)
}

/// The page of a hook's end, `hooks/<pr>.verdict.json`
/// (docs/specs/2026-11-21-plugins-hooks.md, "The verdict"): the head it read
/// and its findings, or that it did not finish. None: no end of `pr`.
pub fn findings(name: &str, pr: u64, file: &[u8]) -> Option<Vec<u8>> {
    let end = End::read(file).filter(|e| e.pr == pr)?;
    let short = &end.head[..12];
    let mut body = format!(
        "<p>Head: <code title=\"{}\">{}</code></p>",
        escape(&end.head),
        escape(short)
    );
    let Some(v) = end.finished() else {
        body.push_str(&format!(
            "<p>The hook did not finish: it ended {}.</p>",
            escape(&end.result)
        ));
        return Some(page(&format!("{name} on #{pr}"), &body, false));
    };
    let word = match v.verdict {
        Word::Pass => "pass",
        Word::Note => "note",
    };
    body.push_str(&format!(
        "<p>Verdict: <strong>{word}</strong></p><p>{}</p>",
        escape(&v.summary)
    ));
    if v.findings.is_empty() {
        body.push_str("<p>No findings.</p>");
    } else {
        body.push_str("<ul>");
        for f in &v.findings {
            let place = match (&f.file, f.line) {
                (Some(file), Some(line)) => format!("<code>{}:{line}</code> ", escape(file)),
                (Some(file), None) => format!("<code>{}</code> ", escape(file)),
                _ => String::new(),
            };
            body.push_str(&format!("<li>{place}{}</li>", escape(&f.text)));
        }
        body.push_str("</ul>");
    }
    Some(page(&format!("{name} on #{pr}"), &body, false))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// At the top level the sign-in opens and the page polls its session;
    /// in a view's opaque frame the page says to open the view in a tab of
    /// its own, and asks nothing of the network.
    #[test]
    fn the_sign_in_runs_at_the_top_and_a_frame_shows_a_prompt_with_no_fetch() {
        let doc = String::from_utf8(sign_in("floorplan", "https://p.example/_auth/start")).unwrap();
        assert!(
            doc.contains(&format!(
                "<p>Sign in with {} to see floorplan.</p>",
                adapter_label()
            )),
            "{doc}"
        );
        assert!(doc.contains(
            "<a href=\"https://p.example/_auth/start\" target=\"_blank\" rel=\"noopener\">"
        ));
        assert!(doc.contains("<p class=\"frame\">"), "{doc}");
        let (framed, top) = POLL.split_once("}else{").expect("two branches");
        assert!(framed.starts_with("if(self.origin==='null'){"), "{POLL}");
        assert!(!framed.contains("fetch"), "{POLL}");
        assert!(
            top.contains("fetch('/_session',{credentials:'same-origin'})"),
            "{POLL}"
        );
        assert!(doc.contains(&format!("<script>{POLL}</script>")));
    }
}
