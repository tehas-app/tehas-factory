//! The host's filing of a drafted plan, on a tick of "File as a new issue".
//! No container runs for it: the planner's container holds a token that
//! reads issues alone, so a confirm inside it was refused by the site. The
//! host opens the plan as the factory, through the blueprints port: the
//! title and the plan exactly as the question the person ticked displayed
//! them (`plan::displayed`, kept at exit 12), mentions disarmed as there,
//! its session's line in it. A spec is a blueprint in the ports' terms, so a site that keeps
//! tickets and blueprints apart files it there too. It carries no marker of
//! the issue it was planned on: the GitHub adapter opens no blueprint with
//! a marker yet, and the dispatcher ties the filed issue to it, as it did
//! the one a confirm filed.
//!
//! A try whose answer says the plan may have been filed leaves `filing` in
//! <keep>, with the wish to close the original that the answer carried, so a
//! lost answer does not lose the close. The next try looks for it before it
//! files again, by the settle rule of an opened blueprint: a search of
//! titles, its hits read whole, one of the factory's own with the same title
//! and the session's line is the one: the line holds the session's id, which
//! no other session has. A search that holds more than it gave, or one
//! that fails, cannot tell: nothing is filed until a try can.
//!
//! A later turn that finds the record without answering the filing settles
//! it before anything else runs (`settle`): the plan is looked for by its
//! title, and no container starts for a session whose plan may stand filed
//! already. Found, the turn ends as filed with the kept wish; not found, the
//! answers are offered again (plan.rs, `reoffer`).

use serde_json::Value;
use std::fs;
use std::num::NonZeroU32;
use std::path::Path;
use tehas_ports::{
    AccountKind, BlueprintHit, BlueprintWrites, Blueprints, Body, Depth, Got, NewBlueprint,
    Outcome, Refusal, Sent, Took, WebLink, Within,
};

/// The record of a try that may have filed the plan.
const FILING: &str = "filing";
/// The record's second line when the answer wished the original closed with
/// the filing. A record of the older hosts holds the session alone and says
/// no wish.
const CLOSE_WISH: &str = "close";
/// How many hits of the title search are read whole.
const LOOKED: u32 = 20;

/// What a tick of "File as a new issue" did.
#[derive(Debug, PartialEq)]
pub(super) enum Filed {
    /// The plan is filed there, by this try or an earlier one.
    At { link: WebLink, title: String },
    /// Nothing was filed, or it may have been and the next try looks first:
    /// why, for the person.
    Not(String),
}

/// Files the plan kept in `keep` by the session `session`, reading through
/// `read` and opening through `write`. `close` is the answer's wish to close
/// the original with the filing: it stands in the record beside the session,
/// so a lost answer of the site does not lose it.
pub(super) fn file(
    keep: &Path,
    session: &str,
    close: bool,
    read: &mut dyn Blueprints,
    write: &mut dyn BlueprintWrites,
) -> Filed {
    let Some((title, spec)) = shown(keep) else {
        return Filed::Not(
            "no plan is kept as its question showed it whole: answer to have the plan drafted again".into(),
        );
    };
    let line = format!("plan-session={session}");
    let record = keep.join(FILING);
    if record.exists() {
        match look(read, &title, &line) {
            Look::There(link) => {
                let _ = fs::remove_file(&record);
                return Filed::At { link, title };
            }
            Look::Unknown(why) => {
                return Filed::Not(format!(
                    "an earlier try may have filed the plan and {why}, so nothing was filed; the next try looks again"
                ))
            }
            Look::NotThere => {}
        }
    }
    // Recorded before it is sent: a try cut off after this may have filed.
    // The wish rides with the session, so the close survives the lost answer.
    let mut text = format!("{session}\n");
    if close {
        text += &format!("{CLOSE_WISH}\n");
    }
    if fs::write(&record, text).is_err() {
        return Filed::Not("the try could not be recorded, so nothing was filed".into());
    }
    let new = NewBlueprint {
        title: title.clone(),
        body: Body::Text(spec),
        markers: Vec::new(),
    };
    match write.open(&new) {
        Ok(posted) => {
            let _ = fs::remove_file(&record);
            Filed::At {
                link: posted.link,
                title,
            }
        }
        Err(o) if maybe(&o) => Filed::Not(format!(
            "the plan may have been filed ({}); the next try looks for it before it files again",
            tehas_adapter_api::caller::said(&o)
        )),
        Err(o) => {
            let _ = fs::remove_file(&record);
            Filed::Not(format!(
                "the plan was not filed: {}",
                tehas_adapter_api::caller::said(&o)
            ))
        }
    }
}

/// Whether a filing of this session is kept pending: the record stands
/// beside the draft until a turn settles it.
pub(super) fn kept(keep: &Path) -> bool {
    keep.join(FILING).is_file()
}

/// What the next turn makes of a kept filing.
#[derive(Debug, PartialEq)]
pub(super) enum Settled {
    /// The filed plan was found: it stands filed, with the kept wish.
    At {
        link: WebLink,
        title: String,
        close: bool,
    },
    /// Nothing stands filed: the answers are offered again (plan.rs).
    Reoffer,
    /// The look could not tell: why. The record waits for the next turn.
    Stay(String),
}

/// The next turn of the session settles the kept filing before anything else
/// runs, and runs nothing itself: it looks for the filed plan by its title,
/// as a lost answer left it. Found: the plan stands filed, with the wish the
/// record kept. Not found: it says so, and the answers are offered again.
/// A site that cannot tell keeps the record for the next turn, as the answer
/// may still stand.
pub(super) fn settle(keep: &Path, read: &mut dyn Blueprints) -> Settled {
    let Some((session, close)) = kept_record(keep) else {
        return Settled::Reoffer;
    };
    let Some(title) = shown(keep).map(|(title, _)| title) else {
        let _ = fs::remove_file(keep.join(FILING));
        return Settled::Reoffer;
    };
    match look(read, &title, &format!("plan-session={session}")) {
        Look::There(link) => {
            let _ = fs::remove_file(keep.join(FILING));
            Settled::At { link, title, close }
        }
        Look::NotThere => {
            let _ = fs::remove_file(keep.join(FILING));
            Settled::Reoffer
        }
        Look::Unknown(why) => Settled::Stay(format!(
            "an earlier try may have filed the plan and {why}; the next turn looks again"
        )),
    }
}

/// What the record says: the session and whether the answer wished the
/// original closed. A record of the session alone, as the older hosts wrote
/// it, is no wish.
fn kept_record(keep: &Path) -> Option<(String, bool)> {
    let text = fs::read_to_string(keep.join(FILING)).ok()?;
    let mut lines = text.lines();
    let session = lines.next().unwrap_or("").trim().to_string();
    let close = lines.any(|l| l.trim() == CLOSE_WISH);
    (!session.is_empty()).then_some((session, close))
}

/// An answer that may have filed it: one sent with no answer, or one that
/// could not be read.
fn maybe(o: &Outcome) -> bool {
    matches!(
        o,
        Outcome::Unavailable {
            sent: Sent::Maybe,
            ..
        } | Outcome::Unread(_)
    )
}

/// The title and the plan the last turn's question displayed (`outcome`
/// keeps them at exit 12).
fn shown(keep: &Path) -> Option<(String, String)> {
    let draft: Value =
        serde_json::from_str(&fs::read_to_string(keep.join("draft.json")).ok()?).ok()?;
    let title = draft.pointer("/shown/title")?.as_str()?.to_string();
    let spec = draft.pointer("/shown/body")?.as_str()?.to_string();
    (!title.trim().is_empty() && !spec.trim().is_empty()).then_some((title, spec))
}

enum Look {
    There(WebLink),
    NotThere,
    /// The look could not tell: why.
    Unknown(String),
}

/// Whether the plan is filed already, by the settle rule of an opened
/// blueprint.
fn look(read: &mut dyn Blueprints, title: &str, line: &str) -> Look {
    let first = NonZeroU32::new(LOOKED).expect("20 is no zero");
    let took = match search(read, title, first) {
        Ok(took) => took,
        Err(o) => {
            return Look::Unknown(format!(
                "the search failed ({})",
                tehas_adapter_api::caller::said(&o)
            ))
        }
    };
    let nos: Vec<_> = took
        .items
        .iter()
        .filter(|h| h.title == title)
        .map(|h| h.no)
        .collect();
    for (_, got) in read.several(&nos, Depth::Cut { notes: 0 }) {
        let Ok(b) = got else {
            return Look::Unknown("a hit of the search could not be read".into());
        };
        let ours = b.author.as_ref().map(|a| a.kind) == Some(AccountKind::Ours);
        if ours && b.title == title && b.body.contains(line) {
            return Look::There(b.link);
        }
    }
    if took.more {
        return Look::Unknown("the search holds more than it gave".into());
    }
    Look::NotThere
}

/// The titles that hold the words of `title`, the caller comparing each whole.
/// The whole title is asked first. The site's search may refuse a word with a
/// sign or an accented letter, and more words than it has room for: only then
/// are the plain words asked, and half of them again while it refuses. Fewer
/// words find more, never less.
fn search(read: &mut dyn Blueprints, title: &str, first: NonZeroU32) -> Got<Took<BlueprintHit>> {
    let whole = read.search(title, Within::Titles, None, first);
    let mut words = plain_words(title);
    if !matches!(whole, Err(Outcome::Refused(Refusal::Invalid))) || words.is_empty() {
        return whole;
    }
    loop {
        match read.search(&words.join(" "), Within::Titles, None, first) {
            Err(Outcome::Refused(Refusal::Invalid)) if words.len() > 1 => {
                words.truncate(words.len() / 2);
            }
            got => return got,
        }
    }
}

/// The words of a title made of letters, digits and signs that every search
/// takes, less the words it reads as OR, AND and NOT.
fn plain_words(title: &str) -> Vec<&str> {
    let takes = |c: char| c.is_ascii_alphanumeric() || "-_.,:;!?/".contains(c);
    let joins = |w: &str| {
        ["OR", "AND", "NOT"]
            .iter()
            .any(|j| w.eq_ignore_ascii_case(j))
    };
    title
        .split_whitespace()
        .filter(|w| w.chars().all(takes) && w.contains(|c: char| c.is_ascii_alphanumeric()))
        .filter(|w| !joins(w))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_core::testdir::TestDir;
    use tehas_ports::fake::{BlueprintsOp, FakeSite, Fault, Faulty, Op, World};
    use tehas_ports::{Actor, Blueprint, Caller, Scope, Site};

    const TITLE: &str = "Count the parts of a widget";
    const SESSION: &str = "3f2a9c1e-0000-4000-8000-000000000001";

    fn spec() -> String {
        format!(
            "## Spec\n\nCount them.\n\n<!-- pi-rukas:provenance v1 plan-session={SESSION} -->\n"
        )
    }

    /// <keep> with the plan exit 12 kept.
    fn keep(name: &str) -> TestDir {
        let d = TestDir::new(&format!("plan-file-{name}"));
        let draft = serde_json::json!({"title": TITLE, "spec": "Count them.",
                                       "shown": {"title": TITLE, "body": spec()}});
        fs::write(d.join("draft.json"), draft.to_string()).unwrap();
        d
    }

    /// Issue 7, which the plan was made on.
    fn world() -> World {
        World::new().ticket(7, |t| t.title("Widgets"))
    }

    fn file_on(site: &impl Site, keep: &Path) -> Filed {
        file_wishing(site, keep, false)
    }

    fn file_wishing(site: &impl Site, keep: &Path, close: bool) -> Filed {
        let (by, c) = (Actor::Ours(Scope::Full), Caller::new("plan"));
        let mut read = site.blueprints(&by, c).unwrap();
        let mut write = site.blueprint_writes(&by, c).unwrap();
        file(keep, SESSION, close, &mut *read, &mut *write)
    }

    fn settle_on(site: &impl Site, keep: &Path) -> Settled {
        let (by, c) = (Actor::Ours(Scope::Full), Caller::new("plan"));
        let mut read = site.blueprints(&by, c).unwrap();
        settle(keep, &mut *read)
    }

    /// The blueprints titled as the plan, read whole.
    fn filed(world: &World) -> Vec<Blueprint> {
        let site = FakeSite::new(world);
        let mut b = site
            .blueprints(&Actor::Operator, Caller::new("test"))
            .unwrap();
        let first = NonZeroU32::new(50).unwrap();
        let hits = b.search(TITLE, Within::Titles, None, first).unwrap();
        let nos: Vec<_> = hits.items.iter().map(|h| h.no).collect();
        b.several(&nos, Depth::Cut { notes: 0 })
            .into_iter()
            .map(|(_, g)| g.unwrap())
            .collect()
    }

    #[test]
    fn the_shown_plan_is_filed_as_the_factory_byte_for_byte() {
        let (w, k) = (world(), keep("files"));
        let Filed::At { title, .. } = file_on(&FakeSite::new(&w), k.path()) else {
            panic!("not filed");
        };
        assert_eq!(title, TITLE);
        let filed = filed(&w);
        assert_eq!(filed.len(), 1);
        assert_eq!(filed[0].body, spec());
        assert!(filed[0].markers.is_empty());
        assert_eq!(
            filed[0].author.as_ref().map(|a| a.kind),
            Some(AccountKind::Ours)
        );
        assert!(!k.join(FILING).exists());
    }

    #[test]
    fn with_no_shown_plan_kept_nothing_is_filed() {
        let (w, k) = (world(), keep("none"));
        fs::write(k.join("draft.json"), r#"{"title": "T", "spec": "S"}"#).unwrap();
        assert!(matches!(
            file_on(&FakeSite::new(&w), k.path()),
            Filed::Not(_)
        ));
        assert!(filed(&w).is_empty());
    }

    /// A try with no answer that filed: the next one finds it and files
    /// nothing more.
    #[test]
    fn a_try_that_may_have_filed_is_looked_for_before_the_next_files() {
        let (w, k) = (world(), keep("maybe-filed"));
        let faulty = Faulty::new(FakeSite::new(&w))
            .on(
                Op::Blueprints(BlueprintsOp::Open),
                Fault::TimeoutMaybe { applied: true },
            )
            .times(1);
        let Filed::Not(why) = file_on(&faulty, k.path()) else {
            panic!("filed");
        };
        assert!(why.contains("may have been filed"), "{why}");
        assert!(k.join(FILING).exists());
        assert!(matches!(file_on(&faulty, k.path()), Filed::At { .. }));
        assert_eq!(filed(&w).len(), 1);
        assert!(!k.join(FILING).exists());
    }

    /// One that did not: the next try finds none and files once.
    #[test]
    fn a_try_that_did_not_file_is_filed_once_by_the_next() {
        let (w, k) = (world(), keep("maybe-not"));
        let faulty = Faulty::new(FakeSite::new(&w))
            .on(
                Op::Blueprints(BlueprintsOp::Open),
                Fault::TimeoutMaybe { applied: false },
            )
            .times(1);
        assert!(matches!(file_on(&faulty, k.path()), Filed::Not(_)));
        assert!(filed(&w).is_empty());
        assert!(matches!(file_on(&faulty, k.path()), Filed::At { .. }));
        assert_eq!(filed(&w).len(), 1);
    }

    /// A look that cannot tell files nothing, and the record stays.
    #[test]
    fn a_look_that_fails_files_nothing() {
        let (w, k) = (world(), keep("look-fails"));
        fs::write(k.join(FILING), SESSION).unwrap();
        let faulty =
            Faulty::new(FakeSite::new(&w)).on(Op::Blueprints(BlueprintsOp::Search), Fault::Timeout);
        let Filed::Not(why) = file_on(&faulty, k.path()) else {
            panic!("filed");
        };
        assert!(why.contains("the search failed"), "{why}");
        assert!(filed(&w).is_empty());
        assert!(k.join(FILING).exists());
    }

    /// The search is asked for the words every search takes.
    #[test]
    fn the_look_asks_for_the_plain_words_of_the_title() {
        let asked = |title| plain_words(title).join(" ");
        assert_eq!(
            asked("Caf\u{e9} menu: don't count [old] parts, twice \u{2014} or 50%"),
            "menu: count parts, twice"
        );
        assert_eq!(
            asked("Status does not show (all) items AND tasks"),
            "Status does show items tasks"
        );
        assert_eq!(asked(TITLE), TITLE);
        assert_eq!(asked("\u{e9}t\u{e9} - [x]"), "");
    }

    /// The earlier filing is found by its whole title: one that shares the
    /// plain words is not it. A search the site refuses as too long is asked
    /// again with fewer words.
    #[test]
    fn a_filing_is_found_under_a_title_the_search_cannot_take_whole() {
        let title = "Count the caf\u{e9}'s parts";
        let k = keep("odd-title");
        let draft = serde_json::json!({"shown": {"title": title, "body": spec()}});
        fs::write(k.join("draft.json"), draft.to_string()).unwrap();
        fs::write(k.join(FILING), SESSION).unwrap();
        let w = world()
            .blueprint(8, |b| b.title("Count the other parts").body(&spec()))
            .blueprint(9, |b| b.title(title).body(&spec()));
        let site = Faulty::new(FakeSite::new(&w))
            .on(
                Op::Blueprints(BlueprintsOp::Search),
                Fault::Refused(Refusal::Invalid),
            )
            .times(1);
        let Filed::At { link, .. } = file_on(&site, k.path()) else {
            panic!("not found");
        };
        assert!(link.as_str().ends_with("/9"), "{}", link.as_str());
        assert_eq!(site.calls(Op::Blueprints(BlueprintsOp::Search)), 2);
        assert_eq!(site.calls(Op::Blueprints(BlueprintsOp::Open)), 0);
    }

    /// A title the search takes whole is asked whole: its plain words alone
    /// would find more titles than one look reads.
    #[test]
    fn a_title_the_search_takes_is_asked_whole() {
        let title = "Add `--json` to status";
        let k = keep("whole-title");
        let draft = serde_json::json!({"shown": {"title": title, "body": spec()}});
        fs::write(k.join("draft.json"), draft.to_string()).unwrap();
        fs::write(k.join(FILING), SESSION).unwrap();
        let w = (0..21).fold(world(), |w, n| {
            w.blueprint(10 + n, |b| {
                b.title(&format!("Add item {n} to status")).body(&spec())
            })
        });
        let w = w.blueprint(40, |b| b.title(title).body(&spec()));
        let site = FakeSite::new(&w);
        let Filed::At { link, .. } = file_on(&site, k.path()) else {
            panic!("not found");
        };
        assert!(link.as_str().ends_with("/40"), "{}", link.as_str());
    }

    /// A person's copy of the plan, its line in it, is not the factory's
    /// filing: the plan is filed.
    #[test]
    fn a_persons_copy_is_not_the_filing() {
        let w = world().blueprint(9, |b| b.title(TITLE).body(&spec()).author("alice"));
        let k = keep("copy");
        fs::write(k.join(FILING), SESSION).unwrap();
        assert!(matches!(
            file_on(&FakeSite::new(&w), k.path()),
            Filed::At { .. }
        ));
        assert_eq!(filed(&w).len(), 2);
    }

    /// A refusal files nothing and leaves no record: the next try files.
    #[test]
    fn a_refusal_leaves_no_record() {
        let (w, k) = (world(), keep("refused"));
        let faulty = Faulty::new(FakeSite::new(&w))
            .on(Op::Blueprints(BlueprintsOp::Open), Fault::Timeout)
            .times(1);
        assert!(matches!(file_on(&faulty, k.path()), Filed::Not(_)));
        assert!(!k.join(FILING).exists());
    }

    /// The answer that files and closes, lost on the way: the record keeps
    /// the wish beside the session. A record of the session alone, as the
    /// older hosts wrote it, reads as no wish.
    #[test]
    fn the_record_keeps_the_close_wish_beside_the_session() {
        let (w, k) = (world(), keep("wish"));
        let faulty = Faulty::new(FakeSite::new(&w))
            .on(
                Op::Blueprints(BlueprintsOp::Open),
                Fault::TimeoutMaybe { applied: true },
            )
            .times(1);
        assert!(matches!(
            file_wishing(&faulty, k.path(), true),
            Filed::Not(_)
        ));
        let said = fs::read_to_string(k.join(FILING)).unwrap();
        assert_eq!(said, format!("{SESSION}\n{CLOSE_WISH}\n"), "{said}");
        fs::write(k.join(FILING), format!("{SESSION}\n")).unwrap();
        assert_eq!(
            kept_record(k.path()),
            Some((SESSION.to_string(), false)),
            "the old form is no wish"
        );
    }

    /// The settle of a kept filing whose plan was filed: it is found by its
    /// title, it says filed with the kept wish, and the record goes with the
    /// find. The plan stands filed once. The turn that runs the settle is
    /// console/tests/plan_turns.rs's law.
    #[test]
    fn a_lost_answer_filed_and_closed_is_found_once_by_the_settle() {
        let (w, k) = (world(), keep("settle-filed"));
        let faulty = Faulty::new(FakeSite::new(&w))
            .on(
                Op::Blueprints(BlueprintsOp::Open),
                Fault::TimeoutMaybe { applied: true },
            )
            .times(1);
        assert!(matches!(
            file_wishing(&faulty, k.path(), true),
            Filed::Not(_)
        ));
        assert!(kept(k.path()));
        let Settled::At { close, title, .. } = settle_on(&FakeSite::new(&w), k.path()) else {
            panic!("the filing was not settled as filed");
        };
        assert!(close, "the lost answer's wish is kept");
        assert_eq!(title, TITLE);
        assert!(!kept(k.path()), "the record goes with the find");
        assert_eq!(filed(&w).len(), 1, "the plan was filed once");
    }

    /// A kept filing whose plan never reached the site: the settle says so
    /// by offering the answers again, the record goes with the look, and the
    /// settle files nothing itself.
    #[test]
    fn a_filing_that_never_reached_the_site_offers_the_answers_again() {
        let (w, k) = (world(), keep("settle-none"));
        let faulty = Faulty::new(FakeSite::new(&w))
            .on(
                Op::Blueprints(BlueprintsOp::Open),
                Fault::TimeoutMaybe { applied: false },
            )
            .times(1);
        assert!(matches!(
            file_wishing(&faulty, k.path(), true),
            Filed::Not(_)
        ));
        assert_eq!(settle_on(&FakeSite::new(&w), k.path()), Settled::Reoffer);
        assert!(!kept(k.path()), "the record goes with the look");
        assert!(filed(&w).is_empty(), "the settle files nothing itself");
    }

    /// A look that cannot tell settles nothing: the record waits with its
    /// wish for the next turn.
    #[test]
    fn a_settle_that_cannot_tell_keeps_the_record() {
        let (w, k) = (world(), keep("settle-unknown"));
        fs::write(k.join(FILING), format!("{SESSION}\n{CLOSE_WISH}\n")).unwrap();
        let faulty =
            Faulty::new(FakeSite::new(&w)).on(Op::Blueprints(BlueprintsOp::Search), Fault::Timeout);
        let Settled::Stay(why) = settle_on(&faulty, k.path()) else {
            panic!("a failed look settled");
        };
        assert!(why.contains("the search failed"), "{why}");
        assert!(kept(k.path()), "the record waits for the next turn");
    }
}
