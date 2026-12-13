//! `tehas-cycle gh-port`: one gh call of the wrapper's table answered by
//! the blueprints port (#4860). The host's gh wrapper (`tehas-gh host`)
//! runs it for a call whose shape is in `tehas_github::gh_shapes` and whose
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

use tehas_core::text::has_marker;
use tehas_github::gh_shapes::{Body as GhBody, Field, Shape};
use tehas_ports::{
    Blueprint, BlueprintNo, BlueprintWrites, Body, Depth, MarkerEdit, NewBlueprint, Outcome,
    Refusal, Sent,
};

/// The port did not take the call and nothing was sent: the wrapper runs
/// the real gh. EX_TEMPFAIL.
pub const NOT_TAKEN: i32 = 75;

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

/// The text of a body, read from where gh would read it. Standard input is
/// not the wrapper's to route: it is gh's alone, so a call with it never
/// comes here, and is read as no body if it does.
fn text_of(body: &GhBody) -> Option<String> {
    match body {
        GhBody::Text(t) => Some(t.clone()),
        GhBody::File(path) => {
            let mut s = String::new();
            std::fs::File::open(path)
                .ok()?
                .take(crate::relay::MAX_BODY + 1)
                .read_to_string(&mut s)
                .ok()?;
            (s.len() as u64 <= crate::relay::MAX_BODY).then_some(s)
        }
        GhBody::Stdin => None,
    }
}

fn no_of(n: std::num::NonZeroU64) -> BlueprintNo {
    BlueprintNo::new(n.get()).expect("a number above zero")
}

/// The fields asked, as gh writes them: one JSON object, its keys sorted,
/// on one line. None when a field asked is not in what the port read: the
/// body as the site holds it, our markers in it, which gh shows.
pub fn view_json(b: &Blueprint, fields: &[Field]) -> Option<String> {
    let mut o = BTreeMap::new();
    for f in fields {
        let v = match f {
            Field::Number => serde_json::Value::from(b.no.get()),
            Field::Title => serde_json::Value::from(b.title.clone()),
            Field::Body => serde_json::Value::from(b.raw.clone()?),
            Field::State => serde_json::Value::from(if b.open { "OPEN" } else { "CLOSED" }),
            Field::Url => serde_json::Value::from(b.link.as_str()),
        };
        o.insert(f.name(), v);
    }
    Some(format!("{}\n", serde_json::to_string(&o).ok()?))
}

/// One shape answered through `w`.
pub fn answer(shape: &Shape, w: &mut dyn BlueprintWrites) -> Said {
    match shape {
        Shape::View { no, fields, .. } => match w.blueprint(no_of(*no), Depth::Cut { notes: 0 }) {
            Ok(b) => match view_json(&b, fields) {
                Some(out) => said(out),
                None => not_taken("the port gave no body as the site holds it"),
            },
            Err(Outcome::NotFound) => failed(&format!("no issue #{no} in this repository")),
            Err(e) => not_taken(e.line()),
        },
        Shape::Comment { no, body, .. } => {
            let Some(text) = text_of(body) else {
                return not_taken("the body could not be read");
            };
            if has_marker(&text) {
                return not_taken("the body holds a tehas marker");
            }
            match w.comment(no_of(*no), &text, &[]) {
                Ok(p) => said(format!("{}\n", p.link.as_str())),
                Err(e) => write_failed("comment", &e),
            }
        }
        Shape::Open { title, body, .. } => {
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
        Shape::Edit {
            no, title, body, ..
        } => {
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
            let read = match w.blueprint(no_of(*no), Depth::Cut { notes: 0 }) {
                Ok(b) => b,
                Err(Outcome::NotFound) => {
                    return failed(&format!("no issue #{no} in this repository"))
                }
                Err(e) => return not_taken(e.line()),
            };
            match w.edit(
                no_of(*no),
                title.as_deref(),
                text.as_deref(),
                &MarkerEdit::default(),
                &read.revision,
            ) {
                Ok(link) => said(format!("{}\n", link.as_str())),
                Err(Outcome::Conflict(_)) => failed(&format!(
                    "#{no} changed after it was read, and was not edited: read it again"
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

    fn shape(words: &str) -> Shape {
        let args: Vec<String> = words.split(' ').map(String::from).collect();
        tehas_github::gh_shapes::shape(&args).expect("a shape")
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
        let made = answer(&shape("issue create --title T --body B"), &mut *h);
        assert_eq!(made.rc, 0, "{made:?}");
        assert!(
            made.out.starts_with("https://") && made.out.ends_with('\n'),
            "{made:?}"
        );
        let no = made
            .out
            .trim_end()
            .rsplit('/')
            .next()
            .and_then(|n| n.parse::<u64>().ok())
            .expect("the link ends in the number");
        let c = answer(&shape(&format!("issue comment {no} --body hi")), &mut *h);
        assert_eq!(c.rc, 0, "{c:?}");
        let e = answer(&shape(&format!("issue edit {no} --title T2")), &mut *h);
        assert_eq!(e.rc, 0, "{e:?}");
        let b = h
            .blueprint(BlueprintNo::new(no).unwrap(), Depth::Cut { notes: 1 })
            .expect("the fake reads it");
        assert_eq!(b.title, "T2");
    }

    #[test]
    fn a_text_with_a_marker_is_left_to_gh_with_nothing_sent() {
        let w = World::new();
        let site = FakeSite::new(&w);
        let mut h = handle(&site);
        for words in [
            "issue create --title T --body <!--tehas:x-->",
            "issue create --title <!--tehas:x--> --body B",
        ] {
            let s = answer(&shape(words), &mut *h);
            assert_eq!(s.rc, NOT_TAKEN, "{words}: {s:?}");
        }
    }

    #[test]
    fn a_body_file_that_cannot_be_read_is_left_to_gh() {
        let w = World::new();
        let site = FakeSite::new(&w);
        let mut h = handle(&site);
        let s = answer(
            &shape("issue comment 1 -F /nonexistent/tehas-gh-port-body"),
            &mut *h,
        );
        assert_eq!(s.rc, NOT_TAKEN, "{s:?}");
    }

    #[test]
    fn a_view_of_no_issue_is_gh_s_failure_not_a_fallback() {
        let w = World::new();
        let site = FakeSite::new(&w);
        let mut h = handle(&site);
        let s = answer(&shape("issue view 999 --json title"), &mut *h);
        assert_eq!(s.rc, 1, "{s:?}");
    }

    #[test]
    fn a_view_prints_the_fields_asked_with_sorted_keys() {
        let w = World::new();
        let site = FakeSite::new(&w);
        let mut h = handle(&site);
        let made = answer(&shape("issue create --title T --body B"), &mut *h);
        let no = made.out.trim_end().rsplit('/').next().unwrap().to_string();
        let s = answer(
            &shape(&format!("issue view {no} --json title,state,number")),
            &mut *h,
        );
        assert_eq!(s.rc, 0, "{s:?}");
        assert_eq!(
            s.out,
            format!("{{\"number\":{no},\"state\":\"OPEN\",\"title\":\"T\"}}\n")
        );
    }
}
