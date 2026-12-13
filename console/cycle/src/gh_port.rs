//! `tehas-cycle gh-port`: one gh call of the wrapper's table answered by
//! the blueprints port (#4860). The host's gh wrapper (`tehas-gh host`)
//! runs it for a call whose shape is in the wrapper's table and whose
//! `--repo` is the factory's own, only where the operator's adapter host
//! serves the ports; the verb opens the operator's site as the cycle's
//! other verbs do, makes the one port call, and prints what gh prints: the
//! issue's or the comment's link for a write, and a JSON object of the
//! fields asked for a view, its keys in order, as gh writes one.
//!
//! [`NOT_TAKEN`] is the answer that lets the wrapper run the real gh
//! instead: the port did not take the call and nothing went to the site.
//! A read gives it on any failure but `not-found`, since a read sent twice
//! changes nothing. A write gives it only when the site was never asked: a
//! title or body with a tehas marker in it (the port writes our markers
//! beside a text, never in it), a body the verb cannot read, or an answer
//! that says the request did not go out. A write that may have reached the
//! site is never sent again by gh: it is said in our words, status 1.
//!
//! An edit is the port's: the issue is read and edited at that revision,
//! so another account's change in between is not overwritten, and the
//! factory's markers on the issue are kept.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::PathBuf;

use tehas_core::text::has_marker;
use tehas_ports::{
    Blueprint, BlueprintNo, BlueprintWrites, Body, Depth, MarkerEdit, NewBlueprint, Outcome,
    Refusal, Sent,
};

/// The port did not take the call and nothing was sent: the wrapper runs
/// the real gh. EX_TEMPFAIL.
pub const NOT_TAKEN: i32 = 75;

/// A text of a call: given whole, or a file to read. The program's wiring
/// reads gh's words into it; standard input is gh's alone and never here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Text {
    Given(String),
    File(PathBuf),
}

/// What a view prints of the issue, by gh's name for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    Number,
    Title,
    Body,
    State,
    Url,
}

impl Shown {
    fn key(self) -> &'static str {
        match self {
            Shown::Number => "number",
            Shown::Title => "title",
            Shown::Body => "body",
            Shown::State => "state",
            Shown::Url => "url",
        }
    }
}

/// One call of the wrapper's table, in tehas's terms, as the program's
/// wiring reads it from gh's words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    View {
        no: BlueprintNo,
        shown: Vec<Shown>,
    },
    Comment {
        no: BlueprintNo,
        body: Text,
    },
    Open {
        title: String,
        body: Text,
    },
    Edit {
        no: BlueprintNo,
        title: Option<String>,
        body: Option<Text>,
    },
}

/// What the verb prints and its status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    pub out: String,
    pub err: String,
    pub rc: i32,
}

fn said(out: String) -> Said {
    Said {
        out,
        err: String::new(),
        rc: 0,
    }
}

fn not_taken(why: &str) -> Said {
    Said {
        out: String::new(),
        err: format!("tehas-gh: the port did not take the call ({why}); gh makes it\n"),
        rc: NOT_TAKEN,
    }
}

fn failed(why: &str) -> Said {
    Said {
        out: String::new(),
        err: format!("tehas-gh: {why}\n"),
        rc: 1,
    }
}

/// Whether a write's failure says the request never went out.
fn unsent(e: &Outcome) -> bool {
    matches!(
        e,
        Outcome::Unavailable { sent: Sent::No, .. } | Outcome::Refused(Refusal::Unsupported)
    )
}

fn write_failed(what: &str, e: &Outcome) -> Said {
    if unsent(e) {
        not_taken(e.line())
    } else {
        failed(&format!("the port did not {what}: {}", e.line()))
    }
}

/// The text of a body, read from where gh would read it, at most the
/// relay's bound.
fn text_of(body: &Text) -> Option<String> {
    match body {
        Text::Given(t) => Some(t.clone()),
        Text::File(path) => {
            let mut s = String::new();
            std::fs::File::open(path)
                .ok()?
                .take(crate::relay::MAX_BODY + 1)
                .read_to_string(&mut s)
                .ok()?;
            (s.len() as u64 <= crate::relay::MAX_BODY).then_some(s)
        }
    }
}

/// The fields asked, as gh writes them: one JSON object, its keys sorted,
/// on one line. None when a field asked is not in what the port read: the
/// body as the site holds it, our markers in it, which gh shows.
pub fn view_json(b: &Blueprint, shown: &[Shown]) -> Option<String> {
    let mut o = BTreeMap::new();
    for f in shown {
        let v = match f {
            Shown::Number => serde_json::Value::from(b.no.get()),
            Shown::Title => serde_json::Value::from(b.title.clone()),
            Shown::Body => serde_json::Value::from(b.raw.clone()?),
            Shown::State => serde_json::Value::from(if b.open { "OPEN" } else { "CLOSED" }),
            Shown::Url => serde_json::Value::from(b.link.as_str()),
        };
        o.insert(f.key(), v);
    }
    Some(format!("{}\n", serde_json::to_string(&o).ok()?))
}

/// One call answered through `w`.
pub fn answer(ask: &Ask, w: &mut dyn BlueprintWrites) -> Said {
    match ask {
        Ask::View { no, shown } => match w.blueprint(*no, Depth::Cut { notes: 0 }) {
            Ok(b) => match view_json(&b, shown) {
                Some(out) => said(out),
                None => not_taken("the port gave no body as the site holds it"),
            },
            Err(Outcome::NotFound) => failed(&format!("no issue #{} in this repository", no.get())),
            Err(e) => not_taken(e.line()),
        },
        Ask::Comment { no, body } => {
            let Some(text) = text_of(body) else {
                return not_taken("the body could not be read");
            };
            if has_marker(&text) {
                return not_taken("the body holds a tehas marker");
            }
            match w.comment(*no, &text, &[]) {
                Ok(p) => said(format!("{}\n", p.link.as_str())),
                Err(e) => write_failed("comment", &e),
            }
        }
        Ask::Open { title, body } => {
            let Some(text) = text_of(body) else {
                return not_taken("the body could not be read");
            };
            if has_marker(title) || has_marker(&text) {
                return not_taken("the text holds a tehas marker");
            }
            let new = NewBlueprint {
                title: title.clone(),
                body: Body::Text(text),
                markers: Vec::new(),
            };
            match w.open(&new) {
                Ok(p) => said(format!("{}\n", p.link.as_str())),
                Err(e) => write_failed("create the issue", &e),
            }
        }
        Ask::Edit { no, title, body } => {
            let text = match body {
                Some(b) => match text_of(b) {
                    Some(t) => Some(t),
                    None => return not_taken("the body could not be read"),
                },
                None => None,
            };
            if title.as_deref().is_some_and(has_marker) || text.as_deref().is_some_and(has_marker) {
                return not_taken("the text holds a tehas marker");
            }
            let read = match w.blueprint(*no, Depth::Cut { notes: 0 }) {
                Ok(b) => b,
                Err(Outcome::NotFound) => {
                    return failed(&format!("no issue #{} in this repository", no.get()))
                }
                Err(e) => return not_taken(e.line()),
            };
            match w.edit(
                *no,
                title.as_deref(),
                text.as_deref(),
                &MarkerEdit::default(),
                &read.revision,
            ) {
                Ok(link) => said(format!("{}\n", link.as_str())),
                Err(Outcome::Conflict(_)) => failed(&format!(
                    "#{} changed after it was read, and was not edited: read it again",
                    no.get()
                )),
                Err(e) => write_failed("edit the issue", &e),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_ports::fake::{FakeSite, World};
    use tehas_ports::{Actor, Caller, Scope, Site};

    fn no(n: u64) -> BlueprintNo {
        BlueprintNo::new(n).expect("a number above zero")
    }

    fn open(title: &str, body: &str) -> Ask {
        Ask::Open {
            title: title.into(),
            body: Text::Given(body.into()),
        }
    }

    fn handle(site: &FakeSite) -> Box<dyn BlueprintWrites> {
        site.blueprint_writes(&Actor::Ours(Scope::Full), Caller::new("gh-port"))
            .expect("the fake opens a handle")
    }

    #[test]
    fn a_create_a_comment_and_an_edit_print_the_link_as_gh_does() {
        let w = World::new();
        let site = FakeSite::new(&w);
        let mut h = handle(&site);
        let made = answer(&open("T", "B"), &mut *h);
        assert_eq!(made.rc, 0, "{made:?}");
        assert!(
            made.out.starts_with("https://") && made.out.ends_with('\n'),
            "{made:?}"
        );
        let n = made
            .out
            .trim_end()
            .rsplit('/')
            .next()
            .and_then(|n| n.parse::<u64>().ok())
            .expect("the link ends in the number");
        let c = answer(
            &Ask::Comment {
                no: no(n),
                body: Text::Given("hi".into()),
            },
            &mut *h,
        );
        assert_eq!(c.rc, 0, "{c:?}");
        let e = answer(
            &Ask::Edit {
                no: no(n),
                title: Some("T2".into()),
                body: None,
            },
            &mut *h,
        );
        assert_eq!(e.rc, 0, "{e:?}");
        let b = h
            .blueprint(no(n), Depth::Cut { notes: 1 })
            .expect("the fake reads it");
        assert_eq!(b.title, "T2");
    }

    #[test]
    fn a_text_with_a_marker_in_any_case_is_left_to_gh_with_nothing_sent() {
        let w = World::new();
        let site = FakeSite::new(&w);
        let mut h = handle(&site);
        for ask in [open("T", "<!--TEHAS:x-->"), open("<!--TEHAS:x-->", "B")] {
            let s = answer(&ask, &mut *h);
            assert_eq!(s.rc, NOT_TAKEN, "{ask:?}: {s:?}");
        }
    }

    #[test]
    fn a_body_file_that_cannot_be_read_is_left_to_gh() {
        let w = World::new();
        let site = FakeSite::new(&w);
        let mut h = handle(&site);
        let s = answer(
            &Ask::Comment {
                no: no(1),
                body: Text::File("/nonexistent/tehas-gh-port-body".into()),
            },
            &mut *h,
        );
        assert_eq!(s.rc, NOT_TAKEN, "{s:?}");
    }

    #[test]
    fn a_view_of_no_issue_is_gh_s_failure_not_a_fallback() {
        let w = World::new();
        let site = FakeSite::new(&w);
        let mut h = handle(&site);
        let s = answer(
            &Ask::View {
                no: no(999),
                shown: vec![Shown::Title],
            },
            &mut *h,
        );
        assert_eq!(s.rc, 1, "{s:?}");
    }

    #[test]
    fn a_view_prints_the_fields_asked_with_sorted_keys() {
        let w = World::new();
        let site = FakeSite::new(&w);
        let mut h = handle(&site);
        let made = answer(&open("T", "B"), &mut *h);
        let n: u64 = made
            .out
            .trim_end()
            .rsplit('/')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        let s = answer(
            &Ask::View {
                no: no(n),
                shown: vec![Shown::Title, Shown::State, Shown::Number],
            },
            &mut *h,
        );
        assert_eq!(s.rc, 0, "{s:?}");
        assert_eq!(
            s.out,
            format!("{{\"number\":{n},\"state\":\"OPEN\",\"title\":\"T\"}}\n")
        );
    }
}
