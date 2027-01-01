//! The open epics of the repository, for the dashboard's epics panel.
//!
//!   console epics <owner/name> <out>
//!
//! An epic is an open ticket with parts, as the board reads them: the board's
//! one `open_work` read answers every open ticket with its parts whole, so
//! the panel needs one read and no search of its own. This keeps the tickets
//! that have parts and writes <out>, live/epics.json:
//!
//!   {generatedAt, repo, epics: [{number, title, url, total, completed, more,
//!     subIssues: [{number, title, url, state}]}], unlinked: [number]}
//!
//! Newest epic first; the sub-issues in the order the board gives them, with
//! `state` "open" or "closed". `total` and `completed` count all of the
//! parts. Only parts of this repository that the read could name are listed:
//! `more` is how many of the total are not, so a part elsewhere, perhaps in
//! a private project, is never named on the public page. A closed epic is
//! not read, so it leaves the file at the next run.
//!
//! `unlinked` is the open tickets carrying the epic mark with no parts,
//! newest first: the mark is a person's word or the poll's
//! (dispatch/src/decide/epic.rs), the parts are what makes the epic, and
//! `tehasbot health` warns about these.
//!
//! The file is written whole or not at all. A read that fails writes nothing
//! and leaves the file there. An item the read cannot answer whole is left
//! out of the one run, with a word on stderr.
//!
//! `tehas epics [--json]` prints the same document on the terminal: one read
//! of the same board, the same builder, and a line per epic in text mode.
//! The document's fields are the ones api/epics.schema.json says.
//!
//! Exit: 0 written or printed; 1 no site was settled, the read failed, or
//! the file could not be written; 64 usage; 78 without a repository setting.

use serde::Serialize;
use std::env;
use std::path::Path;
use tehas_core::file::Temp;
use tehas_core::time;
use tehas_ports::{
    Actor, BoardAsk, Bound, Caller, Depth, Mark, Ref, Scope, Site, TicketKey, WorkItem,
};

/// The most open tickets one read answers. Past it the read answers what it
/// has with `more`, which waits for the next poll.
const OPEN: u32 = 1000;
/// The most of a title or a page the file keeps, in characters.
const SUBJECT_MAX: usize = 300;

/// The document of live/epics.json, and what `tehas epics --json` prints.
/// Its fields sit in the order the file's keys sort to, so the typed write
/// reproduces the pinned bytes of the old untyped one.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Document {
    epics: Vec<Epic>,
    generated_at: String,
    repo: String,
    unlinked: Vec<u64>,
}

/// One epic with its sub-issues, the fields of the file in their sorted order.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Epic {
    completed: u64,
    more: u64,
    number: u64,
    sub_issues: Vec<SubIssue>,
    title: String,
    total: u64,
    url: String,
}

/// A sub-issue of the repository itself, as the file names it.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct SubIssue {
    number: u64,
    state: &'static str,
    title: String,
    url: String,
}

pub fn main(given: &[String]) -> u8 {
    let [repo, out] = given else {
        eprintln!("usage: console epics <owner/name> <out>");
        return 64;
    };
    if repo.split_once('/').is_none() {
        eprintln!("console epics: the repository given is not owner/name");
        return 64;
    }
    let mut site = match settled_site("console epics", repo) {
        Ok(site) => site,
        Err(rc) => return rc,
    };
    let doc = match document(repo, site.as_mut(), &time::iso(time::now())) {
        Ok(doc) => doc,
        Err(why) => {
            eprintln!("console epics: {why}, live/epics.json left as it was");
            return 1;
        }
    };
    let body = match serde_json::to_string(&doc) {
        Ok(body) => body,
        Err(e) => {
            eprintln!("console epics: the document does not print: {e}");
            return 1;
        }
    };
    match put(Path::new(out), &format!("{body}\n")) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("console epics: {out} not written: {e}");
            1
        }
    }
}

const USAGE: &str = "usage: tehas epics [--json]";

/// Whether the arguments ask for `--json`, or 64 with the usage.
pub fn words(given: &[String]) -> Result<bool, u8> {
    crate::commands::json_only(given).inspect_err(|_| {
        eprintln!("{USAGE}");
    })
}

/// The operator's site, or the exit status of its absence. The repository
/// names the panel only; the board it reads is the one the settle gives.
fn settled_site(verb: &str, repo: &str) -> Result<Box<dyn Site>, u8> {
    let (home, pin) = crate::wiring::home_pin();
    let lookup = tehas_core::features::env_lookup;
    match crate::wiring::settle(
        &lookup,
        home.as_deref(),
        pin,
        tehas_ops::github::operator_site_in,
    ) {
        crate::wiring::Settled::Site(site) => Ok(site),
        crate::wiring::Settled::Direct => {
            eprintln!("{verb}: {repo}: no site is settled for this host");
            Err(1)
        }
        crate::wiring::Settled::Refused(why) => {
            eprintln!("{verb}: {repo}: {why}");
            Err(1)
        }
    }
}

/// The document `tehas epics --json` prints: one read of the board, mapped
/// by the builder that writes the live file, so the command and the panel's
/// file never read or build apart.
fn document(repo: &str, site: &mut dyn Site, now: &str) -> Result<Document, String> {
    let (items, skipped) = open_work(site)?;
    for word in skipped {
        eprintln!("console epics: {word}");
    }
    Ok(epics(repo, &items, now))
}

/// The open work, in one read: the board answers every open ticket with its
/// parts whole. Items the read cannot answer whole are left out, each with
/// the word of its own answer.
fn open_work(site: &mut dyn Site) -> Result<(Vec<WorkItem>, Vec<String>), String> {
    let ask = BoardAsk::new(Depth::Cut { notes: 0 });
    let actor = Actor::Ours(Scope::Full);
    let mut board = site.board(&actor, Caller::new("epics")).map_err(|o| {
        format!(
            "the board is not here: {}",
            tehas_adapter_api::caller::said(&o)
        )
    })?;
    let work = board
        .open_work(&ask, Bound::new(OPEN).expect("1000 is not zero"))
        .map_err(|o| tehas_adapter_api::caller::said(&o).to_string())?;
    Ok(take_items(work.items.into_items()))
}

/// The items the read answered, and the word of each one it did not: one
/// ticket past a bound leaves that ticket alone, never the list.
fn take_items(list: Vec<(TicketKey, tehas_ports::Got<WorkItem>)>) -> (Vec<WorkItem>, Vec<String>) {
    let mut items = Vec::new();
    let mut skipped = Vec::new();
    for (key, answer) in list {
        match answer {
            Ok(item) => items.push(item),
            Err(outcome) => {
                skipped.push(format!(
                    "{} left out: {}",
                    key_text(&key),
                    tehas_adapter_api::caller::said(&outcome)
                ));
            }
        }
    }
    (items, skipped)
}

/// A key in the few words a skipped item gets on stderr.
fn key_text(key: &TicketKey) -> String {
    match key {
        TicketKey::Number(n) => format!("#{n}"),
        TicketKey::Key(k) => k.as_str().to_string(),
    }
}

/// The text mode's lines: one per epic, newest first, and the unlinked
/// numbers when there are any.
fn lines(doc: &Document) -> Vec<String> {
    let mut out: Vec<String> = doc
        .epics
        .iter()
        .map(|e| {
            let elsewhere = if e.more > 0 {
                format!(", {} elsewhere", e.more)
            } else {
                String::new()
            };
            format!(
                "#{} {} ({}/{}{}) {}",
                e.number, e.title, e.completed, e.total, elsewhere, e.url
            )
        })
        .collect();
    if !doc.unlinked.is_empty() {
        let unlinked: Vec<String> = doc.unlinked.iter().map(|n| n.to_string()).collect();
        out.push(format!("unlinked: {}", unlinked.join(", ")));
    }
    out
}

/// `tehas epics [--json]`: the open epics on stdout, from the host's site.
pub fn command(given: &[String]) -> u8 {
    let json = match words(given) {
        Ok(j) => j,
        Err(rc) => return rc,
    };
    let repo = env::var("TEHAS_REPO").unwrap_or_default();
    if repo.is_empty() {
        eprintln!("tehas epics: TEHAS_REPO is not set");
        return 78;
    }
    if repo.split_once('/').is_none() {
        eprintln!("tehas epics: TEHAS_REPO is not owner/name");
        return 64;
    }
    let mut site = match settled_site("tehas epics", &repo) {
        Ok(site) => site,
        Err(rc) => return rc,
    };
    let doc = match document(&repo, site.as_mut(), &time::iso(time::now())) {
        Ok(doc) => doc,
        Err(why) => {
            eprintln!("tehas epics: {why}");
            return 1;
        }
    };
    if json {
        match serde_json::to_string(&doc) {
            Ok(body) => tehas_core::outln!("{body}"),
            Err(e) => {
                eprintln!("tehas epics: the document does not print: {e}");
                return 1;
            }
        }
    } else {
        for line in lines(&doc) {
            tehas_core::outln!("{line}");
        }
    }
    0
}

/// The file: the open items with parts, newest first, and the open tickets
/// carrying the epic mark with none.
fn epics(repo: &str, items: &[WorkItem], now: &str) -> Document {
    let mut list: Vec<Epic> = Vec::new();
    let mut unlinked: Vec<u64> = Vec::new();
    for item in items {
        let d = &item.ticket.digest;
        let TicketKey::Number(number) = d.key else {
            continue;
        };
        let number = number.get();
        let parts = &item.ticket.parts;
        if parts.is_empty() {
            if d.marks.contains(&Mark::Epic) {
                unlinked.push(number);
            }
            continue;
        }
        let subs: Vec<SubIssue> = parts
            .iter()
            .filter_map(|p| {
                let Ref::Here(TicketKey::Number(n)) = p.key else {
                    return None;
                };
                let title = p.title.as_deref()?;
                let link = p.link.as_ref()?;
                Some(SubIssue {
                    number: n.get(),
                    state: if p.open { "open" } else { "closed" },
                    title: cut(title),
                    url: cut(link.as_str()),
                })
            })
            .collect();
        list.push(Epic {
            completed: parts.iter().filter(|p| !p.open).count() as u64,
            more: (parts.len() - subs.len()) as u64,
            number,
            sub_issues: subs,
            title: cut(&d.title),
            total: parts.len() as u64,
            url: cut(d.url.as_ref().map_or(d.link.as_str(), |u| u.as_str())),
        });
    }
    list.sort_by_key(|e| std::cmp::Reverse(e.number));
    unlinked.sort_unstable_by(|a, b| b.cmp(a));
    Document {
        epics: list,
        generated_at: now.to_string(),
        repo: repo.to_string(),
        unlinked,
    }
}

/// A title or url, cut at three hundred characters.
fn cut(t: &str) -> String {
    t.chars().take(SUBJECT_MAX).collect()
}

/// Writes the file whole: a side file renamed into place. The edge serves no
/// *.new, so a half-written file is never public.
fn put(out: &Path, body: &str) -> std::io::Result<()> {
    // Anyone is served this file.
    let body = tehas_core::served::Folders::of_file(out).hidden(body);
    tehas_core::file::write_atomic(out, body.as_bytes(), 0o644, &Temp::Pid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::num::NonZeroU64;
    use tehas_ports::fake::{BoardOp, FakeSite, Fault, Faulty, Op, World};
    use tehas_ports::CloseReason;

    const REPO: &str = "acme/widget";

    fn key(n: u64) -> TicketKey {
        TicketKey::Number(NonZeroU64::new(n).unwrap())
    }

    /// A world where #10 is an epic of two parts, one closed, #13 carries
    /// the epic mark with no parts, and #14 is an open ticket of neither.
    fn seeded() -> World {
        World::new()
            .named(REPO)
            .ticket(10, |t| t.title("Issue 10").part(key(11)).part(key(12)))
            .ticket(11, |t| t.title("Sub 11").closed(CloseReason::Done))
            .ticket(12, |t| t.title("Sub 12"))
            .ticket(13, |t| t.title("Issue 13").mark(Mark::Epic))
            .ticket(14, |t| t.title("Issue 14"))
    }

    fn read_items(world: &World) -> Vec<WorkItem> {
        let (items, skipped) = open_work(&mut FakeSite::new(world)).unwrap();
        assert!(skipped.is_empty(), "nothing was skipped: {skipped:?}");
        items
    }

    #[test]
    fn an_issue_with_parts_is_an_epic_and_one_without_is_not() {
        let f = epics(REPO, &read_items(&seeded()), "2026-10-29T10:00:00Z");
        assert_eq!(f.generated_at, "2026-10-29T10:00:00Z");
        assert_eq!(f.repo, REPO);
        assert_eq!(f.epics.len(), 1);
        assert_eq!(f.epics[0].number, 10);
        assert_eq!(f.epics[0].total, 2);
        assert_eq!(f.epics[0].completed, 1);
        assert_eq!(f.epics[0].more, 0);
        assert_eq!(
            f.epics[0].sub_issues,
            vec![
                SubIssue {
                    number: 11,
                    state: "closed",
                    title: "Sub 11".into(),
                    url: "https://fake.test/acme/widget/t/11".into(),
                },
                SubIssue {
                    number: 12,
                    state: "open",
                    title: "Sub 12".into(),
                    url: "https://fake.test/acme/widget/t/12".into(),
                },
            ]
        );
    }

    // The board answers the whole list in one read: a part the reader may
    // not name is counted, never named on the public page.
    #[test]
    fn a_part_the_read_cannot_name_is_counted_and_not_named() {
        let world = World::new()
            .named(REPO)
            .ticket(10, |t| t.title("Issue 10").part(key(11)).part(key(3)))
            .ticket(11, |t| t.title("Sub 11"));
        let f = epics(REPO, &read_items(&world), "t");
        assert_eq!(f.epics[0].sub_issues.len(), 1);
        assert_eq!(f.epics[0].total, 2);
        assert_eq!(f.epics[0].more, 1);
        let printed = serde_json::to_string(&f).unwrap();
        assert!(!printed.contains("\"number\":3"), "{printed}");
    }

    #[test]
    fn parts_that_cannot_be_seen_are_counted_one_by_one_and_not_named() {
        let world = World::new()
            .named(REPO)
            .ticket(10, |t| t.title("Issue 10").mark(Mark::Epic).unseen_parts(2));
        let f = epics(REPO, &read_items(&world), "t");
        assert_eq!((f.epics[0].total, f.epics[0].completed), (2, 0));
        assert_eq!(f.epics[0].more, 2);
        assert!(f.unlinked.is_empty());
        let printed = serde_json::to_string(&f).unwrap();
        assert!(!printed.contains("unknown"), "{printed}");
    }

    #[test]
    fn an_issue_marked_epic_with_no_parts_is_unlinked() {
        let f = epics(REPO, &read_items(&seeded()), "t");
        assert_eq!(f.unlinked, [13]);
        let listed: Vec<u64> = f.epics.iter().map(|e| e.number).collect();
        assert_eq!(listed, [10], "the mark puts no issue on the panel");
        assert!(epics(REPO, &[], "t").unlinked.is_empty());
    }

    #[test]
    fn epics_are_newest_first_and_parts_keep_their_order() {
        let world = World::new()
            .named(REPO)
            .ticket(5, |t| t.title("Issue 5").part(key(9)).part(key(7)))
            .ticket(9, |t| t.title("Sub 9"))
            .ticket(7, |t| t.title("Sub 7"))
            .ticket(8, |t| t.title("Issue 8").part(key(6)))
            .ticket(6, |t| t.title("Sub 6"));
        let f = epics(REPO, &read_items(&world), "t");
        let numbers: Vec<u64> = f.epics.iter().map(|e| e.number).collect();
        assert_eq!(numbers, [8, 5]);
        assert_eq!(f.epics[1].sub_issues[0].number, 9);
    }

    // tehas's own output: its bytes are pinned, so the move of the read
    // behind them changed them only where the board says differently.
    #[test]
    fn the_file_keeps_its_bytes() {
        let f = epics(REPO, &read_items(&seeded()), "2026-10-29T10:00:00Z");
        assert_eq!(
            format!("{}\n", serde_json::to_string(&f).unwrap()),
            include_str!("../tests/fixtures/epics/epics.json")
        );
    }

    // An item the board cannot answer whole leaves the one run, with a word
    // on stderr; the rest of the panel stands.
    #[test]
    fn an_item_the_board_cannot_answer_is_left_out_and_the_rest_stands() {
        let world = seeded();
        let whole = read_items(&world);
        let ok = whole
            .into_iter()
            .find(|i| matches!(i.ticket.digest.key, TicketKey::Number(_)));
        let (items, skipped) = take_items(vec![
            (
                key(13),
                Err(tehas_ports::Outcome::Unread(tehas_ports::Unread::Cut)),
            ),
            (key(10), Ok(ok.expect("the epic"))),
        ]);
        assert_eq!(items.len(), 1, "one failed answer fails that item alone");
        assert_eq!(
            skipped,
            ["#13 left out: the answer is longer than its bound"]
        );
    }

    // The whole read failing is a failed run: the file is left as it was.
    #[test]
    fn a_failed_read_is_a_failed_run() {
        let r = open_work(
            &mut Faulty::new(FakeSite::new(&seeded()))
                .on(Op::Board(BoardOp::OpenWork), Fault::Unreachable),
        );
        assert!(r.is_err(), "no whole answer is no file");
    }

    fn w(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn it_takes_json_alone() {
        assert_eq!(words(&[]), Ok(false));
        assert_eq!(words(&w(&[crate::commands::JSON_FLAG])), Ok(true));
        for bad in [
            &["--soon"][..],
            &[crate::commands::JSON_FLAG, crate::commands::JSON_FLAG],
            &[""],
            &["now"],
        ] {
            assert_eq!(words(&w(bad)), Err(64), "{bad:?}");
        }
    }

    #[test]
    fn the_document_is_the_read_and_the_builder_together() {
        let world = seeded();
        let with_read = {
            let mut site = FakeSite::new(&world);
            document(REPO, &mut site, "t").unwrap()
        };
        assert_eq!(with_read, epics(REPO, &read_items(&world), "t"));
    }

    #[test]
    fn the_text_mode_prints_one_line_per_epic_then_the_unlinked() {
        let doc = Document {
            epics: vec![
                Epic {
                    completed: 2,
                    more: 1,
                    number: 20,
                    sub_issues: vec![],
                    title: "Issue 20".into(),
                    total: 3,
                    url: "u20".into(),
                },
                Epic {
                    completed: 1,
                    more: 0,
                    number: 9,
                    sub_issues: vec![],
                    title: "Issue 9".into(),
                    total: 1,
                    url: "u9".into(),
                },
            ],
            generated_at: "t".into(),
            repo: REPO.into(),
            unlinked: vec![13, 4],
        };
        assert_eq!(
            lines(&doc),
            [
                "#20 Issue 20 (2/3, 1 elsewhere) u20",
                "#9 Issue 9 (1/1) u9",
                "unlinked: 13, 4"
            ]
        );
        let none = Document {
            epics: vec![],
            generated_at: "t".into(),
            repo: REPO.into(),
            unlinked: vec![],
        };
        assert_eq!(lines(&none), Vec::<String>::new());
    }

    #[test]
    fn a_long_title_is_cut() {
        let world = World::new()
            .named(REPO)
            .ticket(10, |t| t.title(&"t".repeat(SUBJECT_MAX + 10)).part(key(11)));
        let world = world.ticket(11, |t| t.title(&"s".repeat(SUBJECT_MAX + 10)));
        let f = epics(REPO, &read_items(&world), "t");
        assert_eq!(f.epics[0].title.chars().count(), SUBJECT_MAX);
        assert_eq!(f.epics[0].sub_issues[0].title.chars().count(), SUBJECT_MAX);
    }

    #[test]
    fn the_file_is_put_whole() {
        let dir = tehas_core::testdir::TestDir::new("epics");
        let out = dir.join("epics.json");
        put(&out, "{}\n").unwrap();
        assert_eq!(fs::read_to_string(&out).unwrap(), "{}\n");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    }

    /// The harm: anyone is served the file, and it names the folder that the factory
    /// stands in.
    #[test]
    fn the_written_epics_name_no_folder_of_the_factory() {
        let home = tehas_core::testdir::TestDir::new("epics-home");
        let live = tehas_core::home::Home::new(&*home).live_dir();
        fs::create_dir(&live).unwrap();
        let out = live.join("epics.json");
        put(&out, &format!("{{\"title\":\"{}/x\"}}\n", home.display())).unwrap();
        assert_eq!(
            fs::read_to_string(&out).unwrap(),
            "{\"title\":\"~/tehas/x\"}\n"
        );
    }

    #[test]
    fn usage_and_the_whole_read_stay_apart() {
        assert_eq!(main(&w(&["only"])), 64);
        assert_eq!(main(&w(&["nope", "out"])), 64);
    }
}
